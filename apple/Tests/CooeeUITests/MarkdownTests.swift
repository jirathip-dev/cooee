// One fixture per element of #245's table, asserting the typed blocks.
import Testing

@testable import CooeeUI

@Test func aParagraphKeepsEveryLineBreakAndABlankLineSplitsIt() {
    #expect(Markdown.blocks("one\ntwo\n\nthree") == [.paragraph("one\ntwo"), .paragraph("three")])
}

@Test func headingsListsAndTasksComeTyped() {
    let blocks = Markdown.blocks("## Plan\n1. read\n2. fix\n  - [x] done\n  - [ ] left")
    #expect(blocks.first == .heading(level: 2, text: "Plan"))
    guard case .list(let items) = blocks.last else { Issue.record("no list"); return }
    #expect(items.map(\.ordinal) == [1, 2, nil, nil])
    #expect(items.map(\.level) == [0, 0, 1, 1])
    #expect(items.map(\.done) == [nil, nil, true, false])
    #expect(items[2].text == "done")
}

@Test func aFenceKeepsItsLanguageAndStaysOpenWhileItStreams() {
    #expect(Markdown.blocks("```swift\nlet a = 1\n```") == [.code(lang: "swift", text: "let a = 1")])
    #expect(Markdown.blocks("Look:\n```sql\nselect 1") == [.paragraph("Look:"), .code(lang: "sql", text: "select 1")])
}

@Test func aTableAlignsItsNumericColumnsRight() {
    let blocks = Markdown.blocks("Summary:\n| Q | Rev |\n|---|--:|\n| Q3 | 4.1 |")
    #expect(
        blocks == [
            .paragraph("Summary:"),
            .table(MarkTable(header: ["Q", "Rev"], trailing: [1], rows: [["Q3", "4.1"]])),
        ]
    )
    #expect(Markdown.blocks("Note:\n~~~sh\necho hi\n~~~") == [.paragraph("Note:"), .code(lang: "sh", text: "echo hi")])
}

@Test func quotesAndRules() {
    #expect(Markdown.blocks("> a\n> b\n\n---") == [.quote("a\nb"), .rule])
}

@Test func inlineMarkdownKeepsBoldAndLineBreaks() {
    let text = Inline.attributed("**$4.1M**\nup")
    #expect(String(text.characters) == "$4.1M\nup")
    #expect(text.runs.contains { $0.inlinePresentationIntent?.contains(.stronglyEmphasized) == true })
}

@Test func syntaxColoursKeywordsStringsCallsAndComments() {
    let tokens = Syntax.tokens("let s = f(\"x\") // note")
    #expect(tokens.first { $0.1 == "let" }?.0 == .keyword)
    #expect(tokens.first { $0.1 == "\"x\"" }?.0 == .string)
    #expect(tokens.first { $0.1 == "f" }?.0 == .call)
    #expect(tokens.last?.0 == .comment)
}
