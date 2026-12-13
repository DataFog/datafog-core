use datafog_core::{
    TextRange,
    workspace::{ErrorCode, MarkerIssueKind, OperationKind, Workspace, WorkspaceFinding},
};

fn finding(label: &str, text: &str) -> WorkspaceFinding {
    WorkspaceFinding::new(
        label,
        text,
        TextRange {
            start: 0,
            end: text.len(),
        },
    )
}
fn commit(workspace: &mut Workspace, label: &str, text: &str, operation: u8) -> String {
    let mut plan = workspace
        .prepare(text, &[finding(label, text)], [operation; 16])
        .unwrap();
    let marker = plan.preview().unwrap().text.clone();
    let parent = plan.expected_head().unwrap();
    let next = plan.candidate_head().unwrap();
    workspace.activate_saved(&mut plan, parent, next).unwrap();
    marker
}
fn forget(workspace: &mut Workspace, markers: &[&str], operation: u8) {
    let codes: Vec<String> = markers.iter().map(|marker| code(marker)).collect();
    let mut plan = workspace.prepare_forget(&codes, [operation; 16]).unwrap();
    let parent = plan.expected_head().unwrap();
    let next = plan.candidate_head().unwrap();
    workspace.activate_saved(&mut plan, parent, next).unwrap();
}
fn code(marker: &str) -> String {
    marker
        .trim_start_matches("[[")
        .trim_end_matches("]]")
        .rsplit_once('_')
        .unwrap()
        .1
        .to_owned()
}

#[test]
fn forgotten_marker_reports_expired_and_others_still_restore() {
    let mut workspace = Workspace::create([1; 16], [2; 16]).unwrap();
    let jane = commit(&mut workspace, "PERSON", "Jane Roe", 3);
    let john = commit(&mut workspace, "PERSON", "John Doe", 4);
    forget(&mut workspace, &[&jane], 5);

    let report = workspace
        .restore_report(&format!("{jane} met {john}"))
        .unwrap();
    assert!(report.text.is_none());
    assert_eq!(report.issues.len(), 1);
    assert_eq!(report.issues[0].kind, MarkerIssueKind::Expired);
    assert_eq!(report.issues[0].kind.as_str(), "expired");
    assert_eq!(workspace.restore(&john).unwrap(), "John Doe");
}

#[test]
fn forgotten_value_gets_a_new_marker_and_its_code_is_never_reissued() {
    let mut workspace = Workspace::create([1; 16], [2; 16]).unwrap();
    let first = commit(&mut workspace, "PERSON", "Jane Roe", 3);
    forget(&mut workspace, &[&first], 4);
    let second = commit(&mut workspace, "PERSON", "Jane Roe", 5);
    assert_ne!(code(&first), code(&second));
    assert_eq!(workspace.restore(&second).unwrap(), "Jane Roe");
    assert_eq!(
        workspace.restore_report(&first).unwrap().issues[0].kind,
        MarkerIssueKind::Expired
    );
}

#[test]
fn forget_records_an_operation_and_round_trips_as_version_4() {
    let mut workspace = Workspace::create([1; 16], [2; 16]).unwrap();
    let jane = commit(&mut workspace, "PERSON", "Jane Roe", 3);
    let mut plan = workspace.prepare_forget(&[code(&jane)], [4; 16]).unwrap();
    let format = plan.snapshot_format().unwrap();
    assert_eq!((format.current_version, format.candidate_version), (3, 4));
    let parent = plan.expected_head().unwrap();
    let next = plan.candidate_head().unwrap();
    workspace.activate_saved(&mut plan, parent, next).unwrap();
    let plan = workspace
        .prepare("Ann Lee", &[finding("PERSON", "Ann Lee")], [5; 16])
        .unwrap();
    let format = plan.snapshot_format().unwrap();
    assert_eq!((format.current_version, format.candidate_version), (4, 4));
    assert_eq!(
        workspace.operations().unwrap().last().unwrap().kind,
        OperationKind::Forget
    );

    let bundle = workspace.export_bundle().unwrap();
    let reopened = Workspace::open_bundle(&bundle).unwrap();
    assert_eq!(reopened.export_bundle().unwrap(), bundle);
    assert_eq!(
        reopened.restore_report(&jane).unwrap().issues[0].kind,
        MarkerIssueKind::Expired
    );
}

#[test]
fn forgetting_every_value_of_a_label_keeps_a_valid_snapshot() {
    let mut workspace = Workspace::create([1; 16], [2; 16]).unwrap();
    let jane = commit(&mut workspace, "PERSON", "Jane Roe", 3);
    let email = commit(&mut workspace, "EMAIL", "jane@example.test", 4);
    forget(&mut workspace, &[&jane, &email], 5);
    let mut reopened = Workspace::open_bundle(&workspace.export_bundle().unwrap()).unwrap();
    let again = commit(&mut reopened, "PERSON", "Jane Roe", 6);
    assert_ne!(code(&again), code(&jane));
}

#[test]
fn forget_rejects_unknown_duplicate_empty_and_retired_codes() {
    let mut workspace = Workspace::create([1; 16], [2; 16]).unwrap();
    let jane = commit(&mut workspace, "PERSON", "Jane Roe", 3);
    let before = workspace.export_bundle().unwrap();
    let jane_code = code(&jane);
    for codes in [
        vec![],
        vec!["ZZZZZZ".to_owned()],
        vec![jane_code.clone(), jane_code.clone()],
    ] {
        let failure = workspace.prepare_forget(&codes, [4; 16]).err().unwrap();
        assert_eq!(failure.code, ErrorCode::InvalidMarker);
    }
    assert_eq!(workspace.export_bundle().unwrap(), before);
    forget(&mut workspace, &[&jane], 5);
    let failure = workspace
        .prepare_forget(&[jane_code], [6; 16])
        .err()
        .unwrap();
    assert_eq!(failure.code, ErrorCode::InvalidMarker);
}

#[test]
fn forget_rejects_a_reused_operation_id() {
    let mut workspace = Workspace::create([1; 16], [2; 16]).unwrap();
    let jane = commit(&mut workspace, "PERSON", "Jane Roe", 3);
    let failure = workspace
        .prepare_forget(&[code(&jane)], [3; 16])
        .err()
        .unwrap();
    assert_eq!(failure.code, ErrorCode::InvalidId);
}

#[test]
fn source_text_with_a_forgotten_marker_still_blocks_preparation() {
    let mut workspace = Workspace::create([1; 16], [2; 16]).unwrap();
    let jane = commit(&mut workspace, "PERSON", "Jane Roe", 3);
    forget(&mut workspace, &[&jane], 4);
    let text = format!("{jane} and Ann Lee");
    let failure = workspace
        .prepare(
            &text,
            &[WorkspaceFinding::new(
                "PERSON",
                "Ann Lee",
                TextRange {
                    start: jane.len() + 5,
                    end: text.len(),
                },
            )],
            [5; 16],
        )
        .err()
        .unwrap();
    assert_eq!(failure.code, ErrorCode::InvalidMarker);
}

fn retirement_boundary_round_trip(distinct_labels: bool) {
    let mut workspace = Workspace::create([1; 16], [2; 16]).unwrap();
    for (batch, count) in [(0, 10_000), (1, 10_000), (2, 1)] {
        let mut text = String::new();
        let mut findings = Vec::new();
        for index in 0..count {
            let value = format!("value{batch}x{index}");
            let label = if distinct_labels {
                format!("LABEL_{}", batch as usize * 10_000 + index)
            } else {
                "PERSON".to_owned()
            };
            let start = text.len();
            text.push_str(&value);
            findings.push(WorkspaceFinding::new(
                label,
                value,
                TextRange {
                    start,
                    end: text.len(),
                },
            ));
            text.push(' ');
        }
        let mut plan = workspace
            .prepare(&text, &findings, [10 + batch * 2; 16])
            .unwrap();
        let markers = plan.preview().unwrap().text.clone();
        let parent = plan.expected_head().unwrap();
        let next = plan.candidate_head().unwrap();
        workspace.activate_saved(&mut plan, parent, next).unwrap();
        let markers: Vec<_> = markers.split_whitespace().collect();
        forget(&mut workspace, &markers, 11 + batch * 2);
        let bundle = workspace.export_bundle().unwrap();
        workspace = Workspace::open_bundle(&bundle).expect("every accepted forget must reopen");
        assert_eq!(workspace.export_bundle().unwrap(), bundle);
        assert!(workspace.recall(&text).unwrap().findings.is_empty());
        assert_eq!(
            workspace.restore_report(markers[0]).unwrap().issues[0].kind,
            MarkerIssueKind::Expired
        );
    }
    let marker = commit(&mut workspace, "PERSON", "New Person", 20);
    assert_eq!(workspace.restore(&marker).unwrap(), "New Person");
    Workspace::open_bundle(&workspace.export_bundle().unwrap()).unwrap();
}

#[test]
fn more_than_the_live_entry_limit_can_be_retired_and_reopened() {
    retirement_boundary_round_trip(false);
}

#[test]
fn label_counters_survive_more_than_the_live_entry_limit_of_retired_labels() {
    retirement_boundary_round_trip(true);
}

#[test]
fn exact_restoration_is_independent_from_legacy_aliases_and_forgetting() {
    use datafog_core::workspace::WorkspaceInput;
    let mut workspace = Workspace::create([1; 16], [2; 16]).unwrap();
    let legacy = commit(&mut workspace, "CUSTOM", "Orchid Delta", 3);
    let values = [
        "Orchid Delta",
        "orchid  Delta",
        "16",
        "May",
        "Zoë",
        "16 Garden Road",
    ];
    let findings = values.map(|value| {
        [finding(
            if value == "16 Garden Road" {
                "ADDRESS"
            } else {
                "CUSTOM"
            },
            value,
        )]
    });
    let inputs: Vec<_> = values
        .iter()
        .zip(&findings)
        .map(|(text, rows)| WorkspaceInput {
            text,
            findings: rows,
        })
        .collect();
    let mut plan = workspace
        .prepare_restore_only_batch(&inputs, [4; 16])
        .unwrap();
    let markers: Vec<_> = plan
        .previews()
        .unwrap()
        .iter()
        .map(|p| p.text.clone())
        .collect();
    assert_ne!(markers[0], legacy);
    assert_ne!(markers[0], markers[1]);
    let parent = plan.expected_head().unwrap();
    let next = plan.candidate_head().unwrap();
    workspace.activate_saved(&mut plan, parent, next).unwrap();
    let mut bytes = workspace.export_bundle().unwrap();
    let mut restored = Workspace::open_bundle(&bytes).unwrap();
    assert_eq!(restored.policy().unwrap().snapshot_version, 5);
    bytes[2] = 6;
    assert!(Workspace::open_bundle(&bytes).is_err());
    for (marker, value) in markers.iter().zip(values) {
        assert_eq!(restored.restore(marker).unwrap(), value);
    }
    assert_eq!(restored.recall("Orchid Delta").unwrap().findings.len(), 1);
    assert!(
        restored
            .recall("$16.22 May Zoë 16 Garden Road")
            .unwrap()
            .findings
            .is_empty()
    );
    forget(&mut restored, &[&legacy], 5);
    assert!(restored.recall("Orchid Delta").unwrap().findings.is_empty());
    assert_eq!(restored.restore(&markers[0]).unwrap(), "Orchid Delta");
    let enabled = commit(&mut restored, "CUSTOM", "May", 6);
    assert_ne!(enabled, markers[3]);
    forget(&mut restored, &[&markers[3]], 7);
    let reopened = Workspace::open_bundle(&restored.export_bundle().unwrap()).unwrap();
    assert_eq!(reopened.recall("May").unwrap().findings.len(), 1);
    assert!(reopened.restore(&markers[3]).is_err());
    assert_eq!(reopened.restore(&enabled).unwrap(), "May");
    assert_eq!(reopened.restore(&markers[1]).unwrap(), "orchid  Delta");
}
