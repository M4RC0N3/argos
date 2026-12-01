//! The Panorama on the Argos's list: `from_argos` gives `build` the asks as the duck-os's read
//! would, for a profile whose Pendências are the Argos's.

use argos_core::panorama::{Rail, RailRow, build, from_argos};
use argos_core::pending::Item;

/// 2026-11-25 12:00:00 UTC.
const NOW: i64 = 1_795_608_000;

fn item(json: &str) -> Item {
    serde_json::from_str(json).unwrap()
}

/// One row stopped on him in conversation `c-um`, its line an hour old.
fn rail() -> Rail {
    Rail {
        rows: vec![RailRow {
            name: "teste-um".into(),
            conversation: Some("c-um".into()),
            front: Some("A frente inventada".into()),
            word: Some("esperando".into()),
            wait: Some("ele".into()),
            line_at: Some(NOW - 3600),
            line_conversation: Some("c-um".into()),
            open: true,
            ..RailRow::default()
        }],
        lines_known: true,
        lines_refused: None,
    }
}

fn items() -> Vec<Item> {
    vec![
        item(
            r#"{"id":"a000000000000001","key":"k1","conversation":"c-um","kind":"task","title":"Rodar o roteiro inventado.","commands":["make -C ~/lugar/inventado restart"],"state":"open","seen_at":1795600800,"session_name":"teste-um"}"#,
        ),
        item(
            r#"{"id":"a000000000000002","key":"k2","conversation":"c-dois","kind":"decision","title":"Trocar agora ou no fim do mês?","state":"open","seen_at":1795593600,"recommendation":"Recomendo no fim do mês, porque o custo é igual."}"#,
        ),
        // checked by an agent, waiting for him: the duck-os's `checked`, which the lens leaves out
        item(
            r#"{"id":"a000000000000003","key":"k1","conversation":"c-um","kind":"task","title":"Ler o relatório.","state":"open","seen_at":1795597200,"note":"Vi o #140 mesclado."}"#,
        ),
        item(
            r#"{"id":"a000000000000004","key":"k1","conversation":"c-um","kind":"task","title":"Tirado por ele.","state":"removed","seen_at":1795597200}"#,
        ),
        item(
            r#"{"id":"a000000000000005","key":"k1","conversation":"c-um","kind":"task","title":"Saiu por prova.","state":"cleared","seen_at":1795597200}"#,
        ),
    ]
}

/// The same asks as the duck-os's `/api/terminal/jobs?pending=1` would read them.
const DUCK_OS: &str = r#"{"here":[
  {"id":"a000000000000001","state":"open","sessionId":"c-um","askedAt":"2026-11-25T10:00:00Z","kind":"task","title":"Rodar o roteiro inventado.","commands":["make -C ~/lugar/inventado restart"],"sessionName":"teste-um"},
  {"id":"a000000000000002","state":"open","sessionId":"c-dois","askedAt":"2026-11-25T08:00:00Z","kind":"decision","title":"Trocar agora ou no fim do mês?","recommendationHtml":"Recomendo no fim do mês, porque o custo é igual."},
  {"id":"a000000000000003","state":"checked","sessionId":"c-um","askedAt":"2026-11-25T09:00:00Z","kind":"task","title":"Ler o relatório."}
],"elsewhere":[]}"#;

#[test]
fn the_argos_list_gives_the_cards_a_duck_os_with_the_same_asks_gives() {
    let argos = build(NOW, 0, Ok(&from_argos(&items())), &rail());
    let duckos = build(NOW, 0, Ok(DUCK_OS), &rail());
    assert_eq!(
        serde_json::to_value(&argos).unwrap(),
        serde_json::to_value(&duckos).unwrap()
    );
    // and the cards are there: the row's ask on its card, the other one among the others
    assert_eq!(argos.fronts.len(), 1);
    assert_eq!(argos.fronts[0].asks[0].id, "a000000000000001");
    assert_eq!(argos.fronts[0].asks[0].from, "teste-um");
    assert_eq!(argos.others.len(), 1);
    assert_eq!(argos.others[0].id, "a000000000000002");
    assert!(argos.others[0].decision);
    assert_eq!(argos.others[0].from, "uma sessão sem nome");
    assert_eq!(argos.others[0].asked, "há 4 h");
}

#[test]
fn a_recommendation_reads_as_written_with_what_looks_like_html() {
    let one = vec![item(
        r#"{"id":"a000000000000006","key":"k2","conversation":"c-dois","kind":"decision","title":"Subir o teto?","state":"open","seen_at":1795593600,"recommendation":"Recomendo <b>não</b> & esperar: a < b, e &lt; fica &lt;."}"#,
    )];
    let p = build(NOW, 0, Ok(&from_argos(&one)), &rail());
    assert_eq!(
        p.others[0].recommendation.as_deref(),
        // An "&lt;" he wrote stays as written: the "&" is escaped first, or it would read as "<".
        Some("Recomendo <b>não</b> & esperar: a < b, e &lt; fica &lt;.")
    );
}

#[test]
fn an_empty_list_reads_as_none_open() {
    let p = build(NOW, 0, Ok(&from_argos(&[])), &rail());
    assert!(p.unread.is_empty(), "{:?}", p.unread);
    assert!(p.others.is_empty());
    assert_eq!(p.fronts[0].asks.len(), 0);
}
