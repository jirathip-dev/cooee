use super::{
    line::Word,
    options::{Folders, letters},
};

const JQ: &str = "\
    -a -c -C -e -j -M -n -r -R -s -S --ascii-output --color-output --compact-output --exit-status \
    --join-output --monochrome-output --null-input --raw-input --raw-output --slurp --sort-keys --tab | \
    --indent";

const AWK_REACHES: [&str; 9] = [
    "system", "getline", "ENVIRON", "ARGV", "PROCINFO", "SYMTAB", "FUNCTAB", "@", "|",
];

pub(super) fn runs(here: &Folders<'_>, name: &str, args: &[Word]) -> bool {
    let (known, harmless): (_, fn(&str) -> bool) = match name {
        "awk" | "gawk" => ("| | -F -v", awk),
        "jq" => (JQ, jq),
        _ => return false,
    };
    here.read(args, letters(known)).is_some_and(|read| {
        let Some((program, files)) = read.plain.split_first() else {
            return false;
        };
        !program.glob && harmless(&program.text) && here.files(files.iter().copied())
    })
}

fn awk(program: &str) -> bool {
    let printed = program.split_once("print").map(|(_, rest)| rest);
    let writes = printed.is_some_and(|rest| rest.contains('>'));
    let logic = program.replace("||", "");
    !writes && !AWK_REACHES.iter().any(|word| logic.contains(word))
}

fn jq(filter: &str) -> bool {
    let end = |c: char| !(c.is_ascii_alphanumeric() || c == '_');
    let reaches = |word: &str| matches!(word, "env" | "ENV" | "import" | "include" | "modulemeta");
    !filter.split(end).any(reaches)
}
