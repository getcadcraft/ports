//! `noteIdentity` of pdf-read.js (0.17.0) against the JS run under Node on 31 records (good and bad ids, the topic of every JSON type, other versions, not objects,
//! broken JSON). Oracle: `MP_APP=<MarkupCraft 0.17.0 app folder> node tests/oracle_js/o_note_identity.mjs tests/data/note_identity_017_oracle.json`.

use cc_io_markup::note_identity::note_identity;
use serde_json::Value;

#[test]
fn what_a_note_still_says() {
    let o: Vec<Value> = serde_json::from_str(include_str!("data/note_identity_017_oracle.json")).expect("oracle");
    assert_eq!(o.len(), 31);
    let (mut ids, mut guids) = (0, 0);
    for r in &o {
        let text = r["text"].as_str().unwrap_or("");
        let got = note_identity(text);
        assert_eq!(got.id.as_deref(), r["id"].as_str(), "id of {text:?}");
        assert_eq!(got.bcf_guid.is_some(), r["hasGuid"] == true, "has topic {text:?}");
        if let Some(g) = &got.bcf_guid {
            assert_eq!(g, &r["bcfGuid"], "topic of {text:?}");
            guids += 1;
        }
        ids += usize::from(got.id.is_some());
    }
    assert_eq!((ids, guids), (9, 7));
}
