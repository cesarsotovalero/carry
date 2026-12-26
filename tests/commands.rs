//! Runs the program as people do.

use std::{fs, process::Command};

#[test]
fn every_command_works() {
    let folder = tempfile::tempdir().unwrap();
    let run = |arguments: &str| {
        let program = Command::new(env!("CARGO_BIN_EXE_carry"))
            .args(arguments.split(' '))
            .current_dir(folder.path())
            .output()
            .unwrap();
        (
            program.status.success(),
            String::from_utf8(program.stdout).unwrap(),
            String::from_utf8(program.stderr).unwrap(),
        )
    };
    let good = |arguments: &str| {
        let (success, output, error) = run(arguments);
        assert!(success, "{arguments}: {error}");
        output
    };
    let whole = good("example eqt-viii");
    let each = whole.replace("waterfall for the whole fund", "waterfall for each deal");
    fs::write(folder.path().join("whole.fund"), &whole).unwrap();
    fs::write(folder.path().join("each.fund"), each).unwrap();
    fs::write(folder.path().join("wrong.fund"), whole.replace(" buy ", " bye ")).unwrap();

    assert!(good("run whole.fund").contains("Carried interest paid                                  306.1"));
    assert!(good("run whole.fund --on 2023-12-31").contains("EQT VIII on 2023-12-31"));
    assert!(good("run whole.fund --json").contains("\"carry_paid\": 30611086565"));
    assert!(good("why whole.fund --on 2025-09-30").contains("until the manager has 20% of the profit"));
    assert!(good("compare whole.fund each.fund").contains("1,489.1"));
    good("excel whole.fund");
    assert!(fs::read(folder.path().join("whole.xlsx")).unwrap().starts_with(b"PK"));

    let (success, _, error) = run("run wrong.fund");
    assert!(!success && error.starts_with("wrong.fund: line 28: expected buy, sell"), "{error}");
}
