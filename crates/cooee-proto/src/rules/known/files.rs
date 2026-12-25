use super::{
    line::Word,
    options::{
        Folders,
        Takes::{Files, Nothing, Text},
        letters,
    },
};

const ALONE: &str = "\
arch uptime whoami:
id: -u -g -n
pwd: -L -P
sw_vers: -productVersion -buildVersion -productName
uname: -a -m -n -p -r -s -v";

const WORDS: &str = "\
basename: -a | | -s
cal dirname false sleep true:
pgrep: -a -f -i -l -n -o -x
seq: -w -# | | -s
tr: -c -C -d -s -u
type which: -a";

const FILES: &str = "\
base64: -d -D --decode | -i -o
cat: -A -b -e -E -n -s -t -T -u -v
chmod: -R -v -x
cksum md5 md5sum sha256sum: -q -r
cmp: -b -l -s
column: -t | -c -s
comm: -i -#
cp: -a -f -i -L -n -p -P -r -R -v
cut: -n -s | -b -c -f | -d
df: -h -k -m
diff: -a -b -B -i -N -q -r -s -u -w -y --brief --color --recursive --side-by-side --unified | -C -U
du: -a -c -h -k -m -s -x --max-depth | -d
file: -b -i -I --brief --mime --mime-type
fold: -b -s | -w
gunzip gzip: -c -d -k -l -n -t -v -#
head: -q -v -# | -c -n
hexdump: -C -c -v -x | -n -s
ls: -1 -a -A -c -C -d -F -g -G -h -i -k -l -m -n -o -p -r -R -s -S -t -T -u -x --color
mkdir: -p -v | -m
mv: -f -i -n -v
nl: | -b -s -v -w
od: -b -c -v -x | -A -j -N -t
paste: -s | -d
readlink realpath: -e -f -m -n -q
rev tac:
shasum: -b | -a
sort: -b -c -C -d -f -g -h -i -m -M -n -r -s -u -V -z | -k | -t
stat: -l -L -n -q -r -s -x | -c -f -t
tail: -f -F -q -r -v -# | -b -c -n
tee: -a
touch: -a -c -m | -d -r -t
tree: -a -C -d -f -h -i -s --dirsfirst --gitignore --noreport | -I -L -P
uniq: -c -d -i -u | -f -s -w
unzip: -j -l -n -o -p -q | -d
wc: -c -l -L -m -w
xxd: -b -i -p -r -u | -c -g -l -s
zip: -j -q -r -y -#";

pub(super) fn runs(here: &Folders<'_>, name: &str, args: &[Word]) -> bool {
    match name {
        "echo" | ":" => true,
        "date" => date(here, args),
        "printf" => printf(args),
        "ps" => ps(here, args),
        "set" => !args.is_empty() && here.allows(args, &Nothing, letters("-e -u -x -o=pipefail")),
        "tar" => tar(here, args),
        "test" => test(here, args),
        _ => [(ALONE, Nothing), (WORDS, Text), (FILES, Files)]
            .iter()
            .any(|(table, takes)| here.knows(table, takes, name, args)),
    }
}

fn date(here: &Folders<'_>, args: &[Word]) -> bool {
    let read = here.read(args, letters("-u | -r"));
    read.is_some_and(|read| read.plain.iter().all(|w| w.text.starts_with('+')))
}

fn printf(args: &[Word]) -> bool {
    let word = |part: &str| {
        let kind = part.trim_start_matches(|c: char| c.is_ascii_digit() || "-+ #.".contains(c));
        kind.is_empty() || kind.starts_with(['s', 'b', 'c', 'q'])
    };
    let format = args.first().filter(|w| !w.glob && !w.text.starts_with('-'));
    format.is_some_and(|w| w.text.split('%').skip(1).all(word))
}

fn ps(here: &Folders<'_>, args: &[Word]) -> bool {
    let read = here.read(args, letters("-a -A -e -f -l -r -u -w -x | -o -p"));
    read.is_some_and(|read| read.plain.iter().all(|w| matches!(&*w.text, "ax" | "aux")))
}

fn tar(here: &Folders<'_>, args: &[Word]) -> bool {
    let Some((verbs, args)) = args.split_first() else {
        return false;
    };
    let known = verbs.text.chars().all(|c| "-cxtzjJvfp".contains(c));
    let local = !args.iter().any(|w| w.text.contains(':'));
    known && local && here.allows(args, &Files, letters("| | | -C"))
}

fn test(here: &Folders<'_>, args: &[Word]) -> bool {
    let plain = |w: &Word| !w.text.contains(['[', '$', '`', '(']);
    let known = letters("-d -e -f -h -L -n -nt -ot -r -s -w -x -z");
    args.iter().all(plain) && here.allows(args, &Files, known)
}
