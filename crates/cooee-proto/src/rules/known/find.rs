use super::{line::Word, options::Folders};
use crate::rules::programs::among;

const PLAIN: &str = "\
    -print -print0 -o -or -a -and -not ! ( ) -empty -prune -ls -depth -xdev -mount -true -false -quit";

const VALUED: &str = "\
    -name -iname -path -ipath -wholename -regex -iregex -regextype -type -size -mtime -mmin -atime -amin \
    -ctime -cmin -maxdepth -mindepth -perm -user -group -links -inum";

pub(super) fn runs(here: &Folders<'_>, args: &[Word]) -> bool {
    let flag = |w: &&Word| among("-H -P -E", &w.text);
    let args = args.get(args.iter().take_while(flag).count()..);
    let (mut left, mut paths) = (args.unwrap_or_default(), true);
    while let Some((first, rest)) = left.split_first() {
        let text = first.text.as_str();
        left = rest;
        paths &= !text.starts_with('-') && !matches!(text, "(" | "!");
        let fine = if paths {
            here.files([first])
        } else if among(VALUED, text) || text == "-newer" {
            let value = left.split_off_first();
            value.is_some_and(|v| text != "-newer" || !v.text.starts_with('-') && here.files([v]))
        } else {
            among(PLAIN, text)
        };
        if !fine {
            return false;
        }
    }
    true
}
