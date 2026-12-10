mod common;
use std::collections::BTreeMap;
#[test]
fn dbg() {
    let corpus: BTreeMap<String, common::CorpusProgram> = common::load_corpus().into_iter().map(|p| (p.name.clone(), p)).collect();
    let path = std::env::var("NXDBG_SCRIPT").unwrap();
    let mut script: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let upto: usize = std::env::var("NXDBG_UPTO").unwrap().parse().unwrap();
    script["steps"].as_array_mut().unwrap().truncate(upto + 1);
    std::env::set_var("NXDBG", "1");
    let _ = common::scripts::run(&corpus, &script);
}
