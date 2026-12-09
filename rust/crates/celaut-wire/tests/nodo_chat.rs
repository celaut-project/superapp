//! nodo src/identity/chat_signature.py:open_entry golden acceptance/refusal vectors.
use celaut_proto::celaut::{Signed, chat::ChatThread};
use celaut_wire::chat;
use prost::Message;

#[test]
fn every_entry_check_matches_nodo_including_client_and_schema() {
    let v: serde_json::Value = serde_json::from_str(include_str!("data/node_chat.json")).unwrap();
    for case in v["cases"].as_array().unwrap() {
        let signed = Signed::decode(hex::decode(case["bytes"].as_str().unwrap()).unwrap().as_slice()).unwrap();
        let read = chat::open_entry(signed.clone(), v["client_ref"].as_str().unwrap(), v["peer_id"].as_str().unwrap());
        assert_eq!(read.is_ok(), case["opens"].as_bool().unwrap(), "{}", case["name"]);
        if let Ok(read) = read {
            assert_eq!(read.signed, signed); // Unknown fields stay in the signed bytes.
            assert_eq!(read.entry.sequence, case["sequence"].as_u64().unwrap());
            assert_eq!(read.entry.body, case["body"].as_str().unwrap());
        }
    }
    let thread = ChatThread::decode(hex::decode(v["thread"].as_str().unwrap()).unwrap().as_slice()).unwrap();
    assert_eq!(thread.entries.len(), 2);
    for signed in thread.entries {
        chat::open_entry(signed, v["client_ref"].as_str().unwrap(), v["peer_id"].as_str().unwrap()).unwrap();
    }
}
