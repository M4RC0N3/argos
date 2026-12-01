//! The installer's rules: where the
//! window may install argosd from, what it does on first launch and after an update, the phrases
//! the three installers share, and the LaunchAgent it writes. No IO.

use std::path::Path;

use argos_core::install::{
    self, DRAG, Fill, First, Found, INSTALLED, Layout, Place, Update, build_id, first_launch,
    launch_agent, place, update,
};

const TEMPLATE: &str = include_str!("../../launchd/com.melo.argosd.plist.in");

#[test]
fn only_argos_in_applications_may_install() {
    let home = Path::new("/Users/ana");
    for program in [
        "/Applications/Argos.app/Contents/MacOS/argos",
        "/Users/ana/Applications/Argos.app/Contents/MacOS/argos",
    ] {
        assert_eq!(
            place(Path::new(program), home),
            Place::Installable,
            "{program}"
        );
    }
}

#[test]
fn anywhere_else_asks_to_be_dragged() {
    let home = Path::new("/Users/ana");
    for program in [
        "/Volumes/Argos/Argos.app/Contents/MacOS/argos",
        "/private/var/folders/xy/abc/T/AppTranslocation/1F2E-3D4C/d/Argos.app/Contents/MacOS/argos",
        // From a disk image with no quarantine, opened where it landed: the lock would stay there.
        "/Users/ana/Downloads/Argos.app/Contents/MacOS/argos",
        // Another user's Applications, another app's name, another program of the app.
        "/Users/bia/Applications/Argos.app/Contents/MacOS/argos",
        "/Applications/Argos 2.app/Contents/MacOS/argos",
        "/Applications/Argos.app/Contents/MacOS/argosd",
        "/Users/ana/argos/target/release/argos",
        // Not resolved: the caller passes the real path.
        "/Applications/../Users/ana/Downloads/Argos.app/Contents/MacOS/argos",
    ] {
        assert_eq!(place(Path::new(program), home), Place::Drag, "{program}");
    }
}

#[test]
fn the_build_is_the_version_and_the_commit() {
    assert_eq!(
        build_id("0.1.0", Some("1e9a2e8d30dd")),
        "0.1.0+1e9a2e8d30dd"
    );
    // A build with no commit given (his make): never equal to a package's.
    assert_eq!(build_id("0.1.0", None), "0.1.0+dev");
    assert_eq!(build_id("0.1.0", Some("")), "0.1.0+dev");
}

#[test]
fn a_window_with_no_argosd_inside_installs_nothing() {
    // His own make install: the app carries no argosd, and his LaunchAgent is make's.
    for (binary, plist, loaded) in [
        (true, true, true),
        (false, false, false),
        (true, true, false),
    ] {
        let found = Found {
            binary,
            plist,
            loaded,
            running: loaded,
        };
        assert_eq!(
            first_launch(false, found, Place::Installable),
            First::NotPackaged
        );
    }
}

#[test]
fn the_first_launch_does_only_what_is_missing() {
    let all = Found {
        binary: true,
        plist: true,
        loaded: true,
        running: true,
    };
    assert_eq!(
        first_launch(true, all, Place::Installable),
        First::Installed
    );
    assert_eq!(first_launch(true, all, Place::Drag), First::Installed);
    // A bootout of his: load what is there, write nothing (a start with no session to close).
    let unloaded = Found {
        loaded: false,
        running: false,
        ..all
    };
    assert_eq!(
        first_launch(true, unloaded, Place::Installable),
        First::Load
    );
    // The binary with no plist (what make uninstall leaves): the plist is written, the binary
    // untouched, and only from a place the lock can keep.
    let no_plist = Found {
        binary: true,
        plist: false,
        loaded: false,
        running: false,
    };
    assert_eq!(
        first_launch(true, no_plist, Place::Installable),
        First::WritePlist
    );
    assert_eq!(first_launch(true, no_plist, Place::Drag), First::Drag);
    // No binary: install, when no argosd runs (a loaded job with no process is booted out
    // first, by the window; it holds no session).
    for (plist, loaded) in [(false, false), (true, false), (true, true)] {
        let found = Found {
            binary: false,
            plist,
            loaded,
            running: false,
        };
        assert_eq!(
            first_launch(true, found, Place::Installable),
            First::Install
        );
        assert_eq!(first_launch(true, found, Place::Drag), First::Drag);
    }
}

#[test]
fn a_running_argosd_is_never_touched_by_a_window() {
    // His argosd whose binary was deleted, a link that broke, a job pointing at another folder:
    // it runs with every session, and a bootout would close them all without his act.
    for (binary, plist, loaded) in [
        (false, true, true),
        (false, false, true),
        (false, false, false),
        (true, false, true),
        (true, false, false),
        (true, true, false),
    ] {
        let found = Found {
            binary,
            plist,
            loaded,
            running: true,
        };
        for place in [Place::Installable, Place::Drag] {
            assert_eq!(
                first_launch(true, found, place),
                First::Running,
                "{found:?} {place:?}"
            );
        }
    }
    assert!(install::RUNNING.contains("nada foi mexido"));
}

#[test]
fn an_unknown_count_is_said_as_unknown() {
    assert_eq!(
        install::newer_unknown(),
        "Há um processo de fundo novo neste Argos. O processo de fundo não respondeu, então não sei quantas sessões estão abertas: atualizar fecha todas as que estiverem; elas voltam fechadas, com retomar."
    );
}

#[test]
fn a_newer_package_never_replaces_the_running_argosd() {
    let bundled = "0.2.0+0123456789abcdef";
    assert_eq!(update(Some(bundled), Some(bundled)), Update::Same);
    assert_eq!(
        update(Some(bundled), Some("0.1.0+fedcba9876543210")),
        Update::Newer
    );
    // An argosd from before the build message says nothing: it is not this build.
    assert_eq!(update(Some(bundled), None), Update::Newer);
    // No argosd in the package (his make install): nothing to offer, whatever runs.
    assert_eq!(update(None, Some(bundled)), Update::Same);
    assert_eq!(update(None, Some("0.1.0+fedcba9876543210")), Update::Same);
    assert_eq!(update(None, None), Update::Same);
}

#[test]
fn the_shared_phrases() {
    assert_eq!(
        INSTALLED,
        "O processo de fundo do Argos está instalado: as sessões vivem nele e seguem abertas quando a janela fecha."
    );
    assert_eq!(
        DRAG,
        "Arraste o Argos para a pasta Aplicativos e abra de lá."
    );
    assert_eq!(
        install::newer(3),
        "Há um processo de fundo novo neste Argos. Atualizar fecha as 3 sessões abertas; elas voltam fechadas, com retomar."
    );
    assert_eq!(
        install::newer(1),
        "Há um processo de fundo novo neste Argos. Atualizar fecha a sessão aberta; ela volta fechada, com retomar."
    );
    assert_eq!(
        install::newer(0),
        "Há um processo de fundo novo neste Argos. Nenhuma sessão está aberta: atualizar não fecha nada."
    );
    assert_eq!(
        install::remove(2, "~/.argos"),
        "Remover fecha as 2 sessões abertas. O estado em ~/.argos fica onde está."
    );
    assert_eq!(
        install::remove(1, "%USERPROFILE%\\.argos"),
        "Remover fecha a sessão aberta. O estado em %USERPROFILE%\\.argos fica onde está."
    );
    assert_eq!(
        install::remove(0, "~/.argos"),
        "Nenhuma sessão está aberta. O estado em ~/.argos fica onde está."
    );
}

#[test]
fn the_layout_hangs_from_the_home() {
    let layout = Layout::of(Path::new("/Users/ana"));
    assert_eq!(layout.home, Path::new("/Users/ana/.argos"));
    assert_eq!(layout.argosd, Path::new("/Users/ana/.argos/bin/argosd"));
    assert_eq!(layout.staged, Path::new("/Users/ana/.argos/bin/argosd.new"));
    assert_eq!(layout.log, Path::new("/Users/ana/.argos/argosd.log"));
    assert_eq!(
        layout.plist,
        Path::new("/Users/ana/Library/LaunchAgents/com.melo.argosd.plist")
    );
}

#[test]
fn the_launch_agent_is_makes_with_the_window_it_was_installed_from() {
    let fill = Fill {
        argosd: Path::new("/Users/ana/.argos/bin/argosd"),
        log: Path::new("/Users/ana/.argos/argosd.log"),
        lang: "pt_BR.UTF-8",
        window: Path::new("/Users/ana/Applications/Argos.app/Contents/MacOS/argos"),
    };
    let plist = launch_agent(TEMPLATE, &fill).unwrap();
    assert!(
        !plist.contains('@'),
        "every placeholder is filled:\n{plist}"
    );
    assert!(plist.contains("<string>/Users/ana/.argos/bin/argosd</string>"));
    assert!(plist.contains("<string>/Users/ana/.argos/argosd.log</string>"));
    assert!(plist.contains("<key>LANG</key>\n        <string>pt_BR.UTF-8</string>"));
    assert!(plist.contains(
        "<key>ARGOS_WINDOW</key>\n        <string>/Users/ana/Applications/Argos.app/Contents/MacOS/argos</string>"
    ));
    // The rest is make's, untouched.
    assert!(plist.contains("<key>ProcessType</key>\n    <string>Interactive</string>"));
    assert!(plist.contains("<key>KeepAlive</key>\n    <true/>"));
}

#[test]
fn a_packaged_argosd_has_the_phone_off() {
    // His phone's passkey is his Mac's (make install-daemon's REMOTE_*): a package from the
    // runner knows no RP ID, and an empty one keeps every remote operation refused.
    let fill = Fill {
        argosd: Path::new("/Users/ana/.argos/bin/argosd"),
        log: Path::new("/Users/ana/.argos/argosd.log"),
        lang: "pt_BR.UTF-8",
        window: Path::new("/Applications/Argos.app/Contents/MacOS/argos"),
    };
    let plist = launch_agent(TEMPLATE, &fill).unwrap();
    assert!(plist.contains("<key>ARGOS_REMOTE_RP_ID</key>\n        <string></string>"));
    assert!(plist.contains("<key>ARGOS_REMOTE_ORIGIN</key>\n        <string></string>"));
    assert_eq!(argos_core::remote::Config::of(Some(""), Some("")), None);
}

#[test]
fn a_path_is_escaped_for_the_plist() {
    let fill = Fill {
        argosd: Path::new("/Users/a&b/.argos/bin/argosd"),
        log: Path::new("/Users/a&b/.argos/argosd.log"),
        lang: "en_US.UTF-8",
        window: Path::new("/Users/a&b/Applications/<Argos>.app/Contents/MacOS/argos"),
    };
    let plist = launch_agent(TEMPLATE, &fill).unwrap();
    assert!(plist.contains("/Users/a&amp;b/.argos/bin/argosd"));
    assert!(plist.contains("&lt;Argos&gt;.app"));
}

#[test]
fn a_template_or_a_value_out_of_the_rule_is_refused() {
    let fill = Fill {
        argosd: Path::new("/Users/ana/.argos/bin/argosd"),
        log: Path::new("/Users/ana/.argos/argosd.log"),
        lang: "pt_BR.UTF-8",
        window: Path::new("/Applications/Argos.app/Contents/MacOS/argos"),
    };
    // Without the LANG entry the window's line has nowhere to go.
    assert!(launch_agent("<plist>@ARGOSD@ @LOG@</plist>", &fill).is_err());
    let broken = Fill {
        lang: "pt_BR\n<key>",
        ..fill
    };
    assert!(launch_agent(TEMPLATE, &broken).is_err());
}

#[test]
fn the_line_follows_what_the_window_hears() {
    use argos_core::install::Heard;
    let mine = "0.2.0+aaaa";
    // A packaged window, connected to the argosd of its own build: nothing to say.
    let mut heard = Heard::new(Some(mine.into()), None);
    heard.connected();
    heard.build(mine);
    assert_eq!(heard.sessions(3), None);
    // Another build runs: the line, with the open sessions counted, and again only on a change.
    heard.connected();
    heard.build("0.1.0+bbbb");
    assert_eq!(heard.sessions(3), Some(Some(install::newer(3))));
    assert_eq!(heard.sessions(3), None);
    assert_eq!(heard.sessions(2), Some(Some(install::newer(2))));
    // While the link is down the line goes (the rail says why it is down).
    assert_eq!(heard.disconnected(), Some(None));
    assert_eq!(heard.disconnected(), None);
    // An argosd from before the build message: its first list decides.
    heard.connected();
    assert_eq!(heard.sessions(1), Some(Some(install::newer(1))));
    // After his act, the new one answers with this build: the line goes.
    heard.connected();
    heard.build(mine);
    assert_eq!(heard.sessions(0), Some(None));
}

#[test]
fn a_window_that_carries_no_argosd_never_says_a_thing() {
    use argos_core::install::Heard;
    let mut heard = Heard::new(None, None);
    heard.connected();
    heard.build("0.1.0+bbbb");
    assert_eq!(heard.sessions(5), None);
    heard.connected();
    assert_eq!(heard.sessions(5), None);
    assert_eq!(heard.disconnected(), None);
}

#[test]
fn what_the_first_launch_said_stays_until_something_else_is_said() {
    use argos_core::install::Heard;
    let mine = "0.2.0+aaaa";
    let mut heard = Heard::new(Some(mine.into()), Some(INSTALLED.into()));
    assert_eq!(heard.shown(), Some(INSTALLED));
    heard.connected();
    heard.build(mine);
    assert_eq!(heard.sessions(0), None);
    assert_eq!(heard.shown(), Some(INSTALLED));
    // The drag line stays through a link that is down: it says why argosd never came.
    let mut dragged = Heard::new(Some(mine.into()), Some(DRAG.into()));
    assert_eq!(dragged.disconnected(), None);
    assert_eq!(dragged.shown(), Some(DRAG));
}

#[test]
fn the_upgrade_runs_only_by_his_hand_in_a_terminal_of_his() {
    use argos_core::install::{Asker, upgrade_refusal};
    let his = Asker {
        argos_session: false,
        argos_terminal: false,
        typed_at_a_terminal: true,
        from_the_installed_binary: false,
    };
    assert_eq!(upgrade_refusal(his), None);
    // From an Argos terminal the bootout would end it mid-swap (Makefile:173).
    for asker in [
        Asker {
            argos_session: true,
            ..his
        },
        Asker {
            argos_terminal: true,
            ..his
        },
    ] {
        assert_eq!(
            upgrade_refusal(asker),
            Some(install::FROM_AN_ARGOS_TERMINAL)
        );
    }
    // "reiniciar" through a pipe is not his hand.
    let piped = Asker {
        typed_at_a_terminal: false,
        ..his
    };
    assert_eq!(upgrade_refusal(piped), Some(install::TYPED_BY_HIM));
    // The installed binary has nothing newer to put in its own place.
    let itself = Asker {
        from_the_installed_binary: true,
        ..his
    };
    assert_eq!(upgrade_refusal(itself), Some(install::FROM_THE_PACKAGE));
}

#[test]
fn the_update_item_is_only_in_an_installed_package_and_only_on_with_a_newer_argosd() {
    use install::{Item, upgrade_item};
    // His make install window carries no argosd: no item.
    assert_eq!(
        upgrade_item(false, Place::Installable, Update::Newer),
        Item::Hidden
    );
    // From the disk image or anywhere it cannot stay: no item, the rail says to drag it.
    assert_eq!(upgrade_item(true, Place::Drag, Update::Newer), Item::Hidden);
    // Installed: there, but only on when the package carries another argosd.
    assert_eq!(
        upgrade_item(true, Place::Installable, Update::Same),
        Item::Disabled
    );
    assert_eq!(
        upgrade_item(true, Place::Installable, Update::Newer),
        Item::Enabled
    );
    assert_eq!(install::UPGRADE_ITEM, "Atualizar o processo de fundo…");
}

#[test]
fn the_word_is_reiniciar_exactly() {
    use install::says_restart;
    assert!(says_restart("reiniciar"));
    // What a terminal or osascript leaves at the end of the line.
    assert!(says_restart("reiniciar\n"));
    assert!(says_restart("reiniciar\r\n"));
    for not in [
        "",
        "\n",
        "Reiniciar",
        "REINICIAR",
        " reiniciar",
        "reiniciar ",
        "reinicia",
        "reiniciar\nreiniciar",
        "sim",
    ] {
        assert!(!says_restart(not), "{not:?}");
    }
}

#[test]
fn the_dialog_says_what_closes_and_asks_for_the_word() {
    use install::upgrade_dialog;
    assert_eq!(
        upgrade_dialog(Some(2)),
        format!(
            "{} Digite reiniciar e clique em Atualizar.",
            install::newer(2)
        )
    );
    assert_eq!(
        upgrade_dialog(None),
        format!(
            "{} Digite reiniciar e clique em Atualizar.",
            install::newer_unknown()
        )
    );
}

#[test]
fn only_reiniciar_from_a_dialog_that_ended_well_updates() {
    use install::{Answer, dialog_answer};
    // osascript prints the typed text, with a line end, when the verb was clicked.
    assert_eq!(dialog_answer(true, "reiniciar\n"), Answer::Restart);
    // The verb with another word, or none.
    assert_eq!(dialog_answer(true, "sim\n"), Answer::No);
    assert_eq!(dialog_answer(true, "\n"), Answer::No);
    assert_eq!(dialog_answer(true, ""), Answer::No);
    // "Agora não", Enter or Esc: the cancel button ends osascript with an error (-128).
    assert_eq!(dialog_answer(false, ""), Answer::No);
    // An osascript error says nothing, even with the word somewhere in its output.
    assert_eq!(dialog_answer(false, "reiniciar\n"), Answer::No);
}

#[test]
fn only_remover_from_a_dialog_that_ended_well_removes() {
    use install::remove_answer;
    assert!(remove_answer(true, "remover\n"));
    // The verb with another word, the update's word, or none.
    assert!(!remove_answer(true, "reiniciar\n"));
    assert!(!remove_answer(true, "sim\n"));
    assert!(!remove_answer(true, ""));
    // "Agora não", Enter or Esc, or an osascript error, even with the word in its output.
    assert!(!remove_answer(false, ""));
    assert!(!remove_answer(false, "remover\n"));
}

#[test]
fn the_dialog_script_is_fixed_text_and_takes_its_words_by_argv() {
    let script = install::UPGRADE_SCRIPT;
    assert!(script.contains("on run argv"));
    assert!(script.contains("item 1 of argv"));
    // Enter and Esc land on "Agora não"; only the verb returns the text.
    assert!(script.contains("default button \"Agora não\""));
    assert!(script.contains("cancel button \"Agora não\""));
    assert!(script.contains("button returned of answer is \"Atualizar\""));
    // Nothing of the moment is put into the script: no count, version or path.
    assert!(!script.contains("sess"));
    assert!(
        script.matches('{').count() == script.matches("buttons {").count(),
        "only the buttons lists"
    );
}

#[test]
fn the_update_item_is_on_while_the_update_line_is() {
    use install::Heard;
    let mut heard = Heard::new(Some("1.0+new".into()), None);
    assert!(!heard.offers_update(), "nothing heard yet");
    heard.connected();
    heard.build("1.0+old");
    assert!(!heard.offers_update(), "no list yet: no count to say");
    heard.sessions(2);
    assert!(heard.offers_update());
    heard.disconnected();
    assert!(
        !heard.offers_update(),
        "no argosd to update while the link is down"
    );
    heard.connected();
    heard.build("1.0+new");
    heard.sessions(2);
    assert!(!heard.offers_update(), "the same build runs");
    // A window with no argosd inside never offers it.
    let mut make = Heard::new(None, None);
    make.connected();
    make.sessions(1);
    assert!(!make.offers_update());
}

#[test]
fn the_dialogs_take_the_argos_icon_by_argv_and_fall_back_without_error() {
    for script in [install::UPGRADE_SCRIPT, install::UPGRADE_RESULT_SCRIPT] {
        // The .icns path is argv's item 2, never put into the script.
        assert!(script.contains("item 2 of argv"), "{script}");
        assert!(script.contains("POSIX file"), "{script}");
        // A path that does not exist (or no item 2) lands on the system's icon, in a try.
        assert!(script.contains("try"), "{script}");
        assert!(
            script.contains("with icon caution") || script.contains("with icon note"),
            "{script}"
        );
        assert!(script.contains("with icon iconFile"), "{script}");
        assert!(
            !script.contains(".icns"),
            "no path of the moment in the script"
        );
    }
    // The result is a dialog with one button, so it can carry the icon too.
    assert!(install::UPGRADE_RESULT_SCRIPT.contains("buttons {\"OK\"}"));
}

#[test]
fn the_menu_item_is_asked_to_change_only_when_its_state_does() {
    // Every argosd message passes by the item, and AppKit's thread answers each set: only a
    // change goes there. The item is made off.
    let item = install::ItemState::default();
    assert!(!item.changed(false));
    assert!(item.changed(true));
    assert!(!item.changed(true));
    assert!(!item.changed(true));
    assert!(item.changed(false));
    assert!(!item.changed(false));
}

#[test]
fn the_same_binary_is_not_swapped_again() {
    use install::already;
    // Checked after his answer: the dialog may have waited while the Terminal swapped it.
    assert!(already(Some(b"new"), Some(b"new")));
    assert!(!already(Some(b"old"), Some(b"new")));
    // A file that does not read is no proof it is the same.
    assert!(!already(None, Some(b"new")));
    assert!(!already(Some(b"new"), None));
    assert!(!already(None, None));
    assert_eq!(
        install::ALREADY,
        "O processo de fundo já é o deste Argos; nada a trocar."
    );
}

#[test]
fn an_argosd_that_did_not_come_back_gets_the_line_that_brings_it() {
    let line = install::not_back(
        "o launchctl bootstrap recusou o LaunchAgent",
        "gui/501",
        Path::new("/Users/someone/Library/LaunchAgents/com.melo.argosd.plist"),
    );
    assert_eq!(
        line,
        "O argosd não voltou (o launchctl bootstrap recusou o LaunchAgent). Para trazê-lo de volta, \
         rode no Terminal: launchctl bootstrap gui/501 '/Users/someone/Library/LaunchAgents/com.melo.argosd.plist'"
    );
    // A home with a quote in its name stays one argument.
    let odd = install::not_back("x", "gui/501", Path::new("/Users/o'neil/a.plist"));
    assert!(
        odd.ends_with(r"launchctl bootstrap gui/501 '/Users/o'\''neil/a.plist'"),
        "{odd}"
    );
}

#[test]
fn the_remove_item_is_only_in_an_installed_package_and_always_on_there() {
    use install::{Item, remove_item};
    // His make install window carries no argosd: no item, make uninstall stays his way.
    assert_eq!(remove_item(false, Place::Installable), Item::Hidden);
    assert_eq!(remove_item(false, Place::Drag), Item::Hidden);
    // From the disk image or anywhere it cannot stay: nothing was installed from there.
    assert_eq!(remove_item(true, Place::Drag), Item::Hidden);
    // Installed: on, with or without a newer argosd; removing needs no new build.
    assert_eq!(remove_item(true, Place::Installable), Item::Enabled);
    assert_eq!(install::REMOVE_ITEM, "Remover o Argos…");
}

#[test]
fn the_word_is_remover_exactly_and_reiniciar_stays_as_it_was() {
    use install::{says, says_remove, says_restart};
    assert!(says_remove("remover"));
    assert!(says_remove("remover\n"));
    assert!(says_remove("remover\r\n"));
    for not in [
        "",
        "Remover",
        " remover",
        "remover ",
        "remove",
        "reiniciar",
        "remover\nx",
    ] {
        assert!(!says_remove(not), "{not:?}");
    }
    // One rule for both words.
    assert!(says("remover", "remover\n"));
    assert!(says("reiniciar", "reiniciar\r\n"));
    assert!(says_restart("reiniciar\n"));
    assert!(!says_restart("remover"));
}

#[test]
fn the_remove_dialog_counts_or_says_it_could_not() {
    use install::remove_dialog;
    let word = "Digite remover e clique em Remover.";
    assert_eq!(
        remove_dialog(Some(3)),
        format!("{} {word}", install::remove(3, "~/.argos"))
    );
    assert_eq!(
        remove_dialog(Some(0)),
        format!("{} {word}", install::remove(0, "~/.argos"))
    );
    // A silent socket is never "nenhuma".
    assert_eq!(
        install::remove_unknown("~/.argos"),
        "Remover fecha as sessões abertas, se houver alguma; o Argos não conseguiu contá-las agora. \
         O estado em ~/.argos fica onde está."
    );
    assert_eq!(
        remove_dialog(None),
        format!("{} {word}", install::remove_unknown("~/.argos"))
    );
    assert!(!remove_dialog(None).contains("Nenhuma"));
}

#[test]
fn the_remove_dialog_is_the_update_dialog_with_another_verb() {
    // One model for both: the same fixed text, the icon and the words by argv, Enter and Esc on
    // "Agora não".
    assert_eq!(
        install::REMOVE_SCRIPT,
        install::UPGRADE_SCRIPT.replace("\"Atualizar\"", "\"Remover\"")
    );
    assert!(install::REMOVE_SCRIPT.contains("button returned of answer is \"Remover\""));
    assert!(install::REMOVE_SCRIPT.contains("cancel button \"Agora não\""));
    assert!(!install::REMOVE_SCRIPT.contains("Atualizar"));
}

#[test]
fn what_the_removal_says_at_the_end() {
    assert_eq!(
        install::REMOVED,
        "O Argos foi para o Lixo, e o processo de fundo parou. O estado em ~/.argos fica onde está."
    );
    assert_eq!(
        install::REMOVE_STUCK,
        "O processo de fundo não saiu em 10 s; ele pode ter parado e fechado as sessões, mas o \
         início da sessão e o app ficaram."
    );
    assert_eq!(
        install::plist_stays(
            "Permission denied",
            Path::new("/Users/someone/Library/LaunchAgents/com.melo.argosd.plist")
        ),
        "O processo de fundo parou, mas o início da sessão não foi apagado (Permission denied): \
         apague /Users/someone/Library/LaunchAgents/com.melo.argosd.plist."
    );
    assert_eq!(
        install::TRASH_REFUSED,
        "O processo de fundo parou e saiu do início da sessão. Arraste o Argos para o Lixo para terminar."
    );
}
