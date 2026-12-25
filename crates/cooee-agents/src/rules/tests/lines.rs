use std::path::Path;

use crate::{
    action::Kind,
    rules::{Asks, Effect, Rule, Rules, tests::act},
};

fn asks(line: &str) -> bool {
    Asks::Risky.unmatched(&act(Kind::Run, line), Path::new("/w"), false) == Effect::Ask
}

#[test]
fn a_comment_a_heredoc_a_quoted_word_or_a_runner_hides_no_command() {
    let mut lines = vec![
        "# Let's merge it\ngh pr merge 5",
        "cat > body.md <<'EOF'\nThis doesn't change the API.\nEOF\ngh pr create --title x --body-file body.md",
        "# Check the owner's token\ncooee send planner hi",
        "# don't stop here\ncat $HOME/.netrc",
        "# don't stop here\necho x > $HOME/.zshrc",
        "git branch --merged | xargs -I {} gh pr merge {}",
        "cat ids.txt | xargs -I {} cooee send {} hi",
        "PR_TITLE=\"Fix the bug\" gh pr create --fill",
        "env MSG=\"hello there\" cooee send planner hi",
        "env -S \"gh pr merge 5\"",
        "cat $PWD/../other/.env",
        "cp \"$PWD/../other/config.json\" .",
        "docker run -v \"$PWD/..:/app\" node ls",
        "DIR=$DIR/x; cat $DIR/y",
        "function deploy { gh pr merge 5; }; deploy",
        "awk 'BEGIN{system(\"gh pr merge 5\")}'",
        "perl -ne 'system(\"gh pr merge 5\")'",
        "python3.12 -c \"import subprocess; subprocess.run(['gh','pr'])\"",
        "python3 - <<'EOF'\nimport subprocess\nsubprocess.run([\"gh\", \"pr\"])\nEOF",
        "bash <<EOF\ngh pr merge 5\nEOF",
        "cat <<EOF\n$(gh pr merge 5)\nEOF",
        "git rebase --exec \"gh pr merge 5\" main",
        "git submodule foreach 'gh pr merge 5'",
        "xargs -d ' ' gh pr close",
        "c=gh; $c pr merge 5",
        "pnpm wrangler deploy",
        "yarn vercel --prod",
        "bun run wrangler deploy",
        "pnpm --filter web exec wrangler deploy",
        "uvx --from awscli aws s3 ls",
        "uv run --with build twine upload dist/*",
        "uv tool run twine upload x",
        "python3 -u -m twine upload x",
        "deploy(){ wrangler deploy; }; deploy",
        "caffeinate -d gh pr merge",
        "op run -- gh pr merge",
        "mise exec -- gh pr merge",
        "setsid gh pr merge",
        ">out.txt gh pr list",
        "setsid git push",
        "xargs git push",
        "fd -x gh pr view",
        "fly deploy",
        "railway up",
        "npx eas submit",
        "git config --global user.name x",
        "https GET example.com",
    ];
    lines.retain(|line| !asks(line));
    assert!(lines.is_empty(), "{lines:#?}");
}

#[test]
fn everyday_lines_with_quotes_comments_and_heredocs_run() {
    let mut lines = vec![
        "git commit -m \"clean up imports\"",
        "git commit -m \"fix push after the gh login\"",
        "git commit -m \"$(cat <<'EOF'\nx\nEOF\n)\" # asks: it hides a command",
        "cat > notes.md <<'EOF'\nSet $HOME and run /usr/bin/env, don't use curl.\nEOF",
        "grep -rn \"main()\" cooee",
        "MSG=\"fix the bug\"; git commit -m \"$MSG\"",
        "for f in *.png; do mv \"$f\" \"${f%.png}.webp\"; done",
        "# don't run all of it\ncargo test -p cooee-hub",
        "ls -la # what's here",
        "cargo test -p cooee",
        "if cargo test -p cooee; then echo ok; fi",
        "for crate in cooee shed; do cargo check -p $crate; done",
        "env RUST_LOG=debug cargo test -p shed",
        "tar czf out.tgz cooee",
        "python3 -c \"print('hi')\"",
        "node scripts/build.mjs --watch",
        "npm run build",
        "cat src/a.rs | grep -v security",
        "ls $PWD/src",
        "find . -name '*.rs' -exec grep -l cooee {} +",
        "sed -i '' 's/shed/cooee/' README.md",
        "jq '.scripts | keys' package.json",
        "git log --format='%h %s' | head -5",
        "git stash && cargo test && git stash pop",
        "test -f a.txt && echo yes || echo no",
        "awk -F: '{print $1}' a.txt",
        "case \"$1\" in a) ls;; esac",
        "mkdir -p out && cp -r cooee out/",
        "swift test --filter A 2>&1 | tail -5",
    ];
    lines.retain(|line| asks(line) != line.contains("# asks"));
    assert!(lines.is_empty(), "{lines:#?}");
}

#[test]
fn an_allow_rule_answers_nothing_after_a_comment_or_inside_a_shells_text() {
    let folder = Path::new("/w");
    let rule = |pattern: &str| Rule::parse("allow", "run", pattern, None).unwrap();
    let rules = Rules {
        asks: Some(Asks::All),
        rule: ["cargo test *", "echo *", "bash *", "npm test *"]
            .map(rule)
            .to_vec(),
    };
    for (line, effect) in [
        ("cargo test # don't\necho x > /h/.zshrc", Effect::Ask),
        ("bash -c 'echo x > /tmp/x'", Effect::Ask),
        ("npm test > {a,/tmp/x}", Effect::Ask),
        ("cargo test # don't\necho x > a.txt", Effect::Allow),
        ("bash -c 'echo x > a.txt'", Effect::Allow),
    ] {
        let got = rules.decide(&act(Kind::Run, line), folder, Effect::Ask);
        assert_eq!(got.effect, effect, "{line}");
    }
}

#[test]
fn reading_a_long_odd_line_stays_quick() {
    let pieces = [
        "0) ", "-exec ", "a=b) ", "git ", "<<A ", "# '\n", "$x ", "'", "f(){ ", "a=1;",
    ];
    for piece in pieces {
        let at = crate::clock::instant();
        asks(&piece.repeat(20_000));
        let took = at.elapsed();
        assert!(
            took < std::time::Duration::from_secs(4),
            "{piece:?} took {took:?}"
        );
    }
}
