use super::{
    line::Word,
    options::{Folders, letters},
};

const GREP: &str = "\
    -a -b -c -E -F -G -h -H -i -I -l -L -n -o -P -q -r -R -s -U -v -w -x -z -# --after-context \
    --before-context --binary-files --color --colour --context --count --extended-regexp \
    --files-with-matches --files-without-match --fixed-strings --ignore-case --invert-match \
    --line-number --line-regexp --no-filename --no-messages --only-matching --perl-regexp --quiet \
    --recursive --silent --text --with-filename --word-regexp | -A -B -C -m --exclude --exclude-dir \
    --include --max-count | -e --regexp";

const GIT: &str = "\
    -a -c -E -F -G -h -H -i -I -l -L -n -o -p -P -q -v -w -W -z -# --all-match --and --break --cached \
    --color --context --count --extended-regexp --files-with-matches --files-without-match \
    --fixed-strings --function-context --heading --ignore-case --invert-match --line-number --max-count \
    --max-depth --name-only --no-color --not --only-matching --or --perl-regexp --quiet --show-function \
    --untracked --word-regexp | -A -B -C -m | -e";

const RG: &str = "\
    -a -b -c -F -H -i -I -l -L -n -N -o -p -P -q -s -S -u -U -v -w -x --case-sensitive --column --count \
    --count-matches --files --files-with-matches --files-without-match --fixed-strings --follow \
    --heading --hidden --ignore-case --invert-match --json --line-number --multiline --no-filename \
    --no-heading --no-ignore --no-line-number --no-messages --null --only-matching --passthru --pcre2 \
    --quiet --smart-case --stats --text --trim --vimgrep --with-filename --word-regexp | -A -B -C -d -E \
    -j -m -M -t -T --after-context --before-context --color --colors --context --max-columns --max-count \
    --max-depth --sort --sortr --threads --type --type-not | -e -g -r --glob --iglob --regexp --replace";

pub(super) fn runs(here: &Folders<'_>, name: &str, args: &[Word]) -> bool {
    match name {
        "grep" | "egrep" | "fgrep" => search(here, args, GREP),
        "rg" => search(here, args, RG),
        _ => false,
    }
}

pub(super) fn git_grep(here: &Folders<'_>, args: &[Word]) -> bool {
    search(here, args, GIT)
}

fn search(here: &Folders<'_>, args: &[Word], known: &'static str) -> bool {
    here.read(args, letters(known)).is_some_and(|mut read| {
        let given = read.has("-e --regexp --files");
        let pattern = usize::from(!given && !read.plain.is_empty());
        read.plain.drain(..pattern);
        read.files()
    })
}
