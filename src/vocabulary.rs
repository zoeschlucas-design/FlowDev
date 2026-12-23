use super::*;
use std::{collections::HashSet, sync::OnceLock};
pub struct Registry {
    pub preferred: HashMap<&'static str, &'static str>,
    pub index: HashMap<&'static str, Vec<(&'static str, &'static str)>>,
    pub reserved: HashSet<&'static str>,
    pub numbers: HashMap<String, i64>,
}
pub fn registry() -> &'static Registry {
    static DATA: OnceLock<Registry> = OnceLock::new();
    DATA.get_or_init(build)
}
fn build() -> Registry {
    let mut v = Registry {
        preferred: HashMap::new(),
        index: HashMap::new(),
        reserved: HashSet::new(),
        numbers: HashMap::new(),
    };
    for row in include_str!("../vocabulary/fsv.tsv").lines().skip(1) {
        let f: Vec<_> = row.split('\t').collect();
        assert_eq!(f.len(), 6);
        v.preferred.insert(f[0], f[1]);
        for phrase in std::iter::once(f[1]).chain(f[2].split('|').filter(|s| !s.is_empty())) {
            v.reserved.extend(phrase.split_whitespace());
            if f[0] == "set" && phrase == "is" {
                continue;
            }
            v.index
                .entry(phrase.split_whitespace().next().unwrap())
                .or_default()
                .push((phrase, f[0]));
        }
    }
    for list in v.index.values_mut() {
        list.sort_by_key(|(s, _)| std::cmp::Reverse(s.len()))
    }
    v.reserved.extend("to as be equal from by and save the answer with returning a whole number decimal text boolean nothing true false hundred negative".split_whitespace());
    let small:Vec<_>="zero one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen".split_whitespace().collect();
    let tens: Vec<_> = "twenty thirty forty fifty sixty seventy eighty ninety"
        .split_whitespace()
        .collect();
    v.reserved.extend(small.iter().chain(&tens).copied());
    for n in 0..1000 {
        let mut words = Vec::new();
        if n >= 100 {
            words.extend([small[n / 100], "hundred"])
        }
        let rem = n % 100;
        if rem >= 20 {
            words.push(tens[rem / 10 - 2]);
            if rem % 10 != 0 {
                words.push(small[rem % 10])
            }
        } else if rem != 0 || n == 0 {
            words.push(small[rem])
        }
        v.numbers.insert(words.join(" "), n as i64);
    }
    v
}
