//! The window's own keys as items of the app menu (spec §8.9): Cmd+1…9 by the session's number,
//! Cmd+N, Cmd+B, Cmd+Esc and Ctrl+Enter in Sessões, and Cmd+Shift+P, Cmd+Shift+1…9 and, in its
//! own submenu, Ctrl+Cmd+1…9 in Perfis, which ends with "Novo perfil…".
//! macOS hands a key equivalent the page did not take to the menu, whatever
//! has the keyboard, the duck-os page in the reading column included: its keys never reach the
//! window's own listener, being another origin's. The page acts on each item it is told of, with
//! the same action as the key it stands for, so a key both reach does the same thing twice,
//! harmlessly; Ctrl+Enter sends, so the page takes that one only with the keyboard in the column,
//! and Cmd+B and the pause's Shift+Cmd+. undo themselves, so the page counts one press.

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, Runtime};

/// The event the page hears an item of the Sessões menu by; its payload is the item's id.
pub const SESSION_KEY: &str = "session-key";

/// One item of the Sessões menu: the id the page reads it by (`menuKeyAction`), its label and
/// its accelerator.
pub struct SessionKey {
    pub id: String,
    pub label: String,
    pub accelerator: String,
}

/// The Mac's accelerator, or the Ctrl one of Windows and Linux: there the Windows key, or Super, never reaches
/// the window, so Ctrl+1…9 for the rows and Ctrl+Shift with a letter for the rest, leaving Claude
/// Code its Ctrl letters; never Ctrl+Alt, the AltGr of an ABNT2 keyboard. The page's
/// `windowsKeyAction` reads the same table.
fn accel(mac: &str, ctrl: &str) -> String {
    if cfg!(target_os = "macos") { mac } else { ctrl }.to_string()
}

/// Nova sessão (Cmd+N), Sessão 1…9 (Cmd+1…9), Ver todas (Cmd+Esc), the rail (Cmd+B), Enviar
/// agora (Ctrl+Enter), the Pendências do Argos (Cmd+Alt+P), then the company map (Cmd+Shift+M).
pub fn session_keys() -> Vec<SessionKey> {
    let mut keys = vec![SessionKey {
        id: "new-session".into(),
        label: "Nova sessão".into(),
        accelerator: accel("CmdOrCtrl+N", "Ctrl+Shift+N"),
    }];
    keys.extend((1..=9).map(|n| SessionKey {
        id: format!("session-{n}"),
        label: format!("Sessão {n}"),
        accelerator: accel(&format!("CmdOrCtrl+{n}"), &format!("Ctrl+{n}")),
    }));
    keys.push(SessionKey {
        id: "toggle-overview".into(),
        label: "Ver todas as sessões".into(),
        accelerator: accel("CmdOrCtrl+Escape", "Ctrl+Shift+O"),
    });
    keys.push(SessionKey {
        id: "toggle-rail".into(),
        label: "Esconder ou mostrar o trilho".into(),
        accelerator: accel("CmdOrCtrl+B", "Ctrl+Shift+B"),
    });
    keys.push(SessionKey {
        id: "move-up".into(),
        label: "Mover a sessão para cima".into(),
        accelerator: accel("CmdOrCtrl+Alt+Up", "Ctrl+Shift+Up"),
    });
    keys.push(SessionKey {
        id: "move-down".into(),
        label: "Mover a sessão para baixo".into(),
        accelerator: accel("CmdOrCtrl+Alt+Down", "Ctrl+Shift+Down"),
    });
    keys.push(SessionKey {
        id: "send-now".into(),
        label: "Enviar agora".into(),
        accelerator: "Ctrl+Enter".into(),
    });
    keys.push(SessionKey {
        id: "argos-pending".into(),
        label: "Pendências do Argos".into(),
        accelerator: accel("CmdOrCtrl+Alt+P", "Ctrl+Shift+P"),
    });
    // The company map (slice 3.5, part D). The page does nothing with it in a profile with no company.
    keys.push(SessionKey {
        id: "company-map".into(),
        label: "Mapa da empresa".into(),
        accelerator: accel("CmdOrCtrl+Shift+M", "Ctrl+Shift+M"),
    });
    keys
}

/// Próximo perfil (Cmd+Shift+P), then Perfil 1…9 (Cmd+Shift+1…9): the digits of the sessions with
/// one more key, by the profile's place in the title's menu (his request of 12/11, Shift in place of
/// Ctrl since his request of 13/11). Ctrl+Cmd+1…9 stays (`profile_ctrl_keys`): macOS keeps
/// Cmd+Shift+3, 4 and 5 for its screenshots, and those never reach the window.
pub fn profile_keys() -> Vec<SessionKey> {
    let mut keys = vec![SessionKey {
        id: "switch-profile".into(),
        label: "Próximo perfil".into(),
        // Off the Mac, Ctrl+Shift+P is the Pendências do Argos': F, of perfil.
        accelerator: accel("CmdOrCtrl+Shift+P", "Ctrl+Shift+F"),
    }];
    keys.extend((1..=9).map(|n| SessionKey {
        id: format!("profile-{n}"),
        label: format!("Perfil {n}"),
        accelerator: accel(&format!("CmdOrCtrl+Shift+{n}"), &format!("Ctrl+Shift+{n}")),
    }));
    keys
}

/// Perfil 1…9 again, by Ctrl+Cmd+1…9 (his choice of 13/11: the keys of 12/11 keep working), in a
/// submenu of Perfis of their own: an item has one accelerator, and the menu is what hears a window
/// key while the keyboard is in the reading column's page, so the third profile, whose Cmd+Shift+3
/// macOS takes, still has a key there.
pub fn profile_ctrl_keys() -> Vec<SessionKey> {
    (1..=9)
        .map(|n| SessionKey {
            id: format!("profile-ctrl-{n}"),
            label: format!("Perfil {n}"),
            accelerator: format!("Ctrl+CmdOrCtrl+{n}"),
        })
        .collect()
}

/// "Novo perfil…", the last item of Perfis (slice 3 part D): the page opens its dialog. No key of
/// its own: the window keeps none free for it, and the rail's title menu has the same line.
pub const NEW_PROFILE: (&str, &str) = ("new-profile", "Novo perfil…");

/// The pause of every session, the last item of Sessões on the Mac (`#[cfg(target_os = "macos")]`
/// where it is built): the page pauses, or resumes while a pause holds, as by Shift+Cmd+. ; its words
/// follow the pause (`pause_label`). Only the Mac has the item and the key: on Linux the rail's
/// button pauses with no key, and on Windows, which cannot pause yet, there is neither.
pub const PAUSE: &str = "pause-sessions";

/// Shift+Cmd+. , free in the window and in the menus (macOS keeps Cmd+. for cancel, not with Shift).
pub const PAUSE_ACCELERATOR: &str = "CmdOrCtrl+Shift+Period";

/// The pause item's words: pause while none holds, resume while one does.
pub fn pause_label(paused: bool) -> &'static str {
    if paused {
        "Retomar as sessões pausadas"
    } else {
        "Pausar todas as sessões"
    }
}

/// The pause item, for its words to follow the pause: a child of one of the menu's submenus.
#[cfg(target_os = "macos")]
pub fn pause_item(app: &AppHandle<tauri::Wry>) -> Option<MenuItem<tauri::Wry>> {
    let menu = app.menu()?;
    let items = menu.items().ok()?;
    items
        .iter()
        .filter_map(|i| i.as_submenu())
        .find_map(|s| s.get(PAUSE))
        .and_then(|i| i.as_menuitem().cloned())
}

/// The app menu's update item, his act from the window (`install::upgrade`): the shell acts on
/// it, never the page (`goes_to_page` says no).
pub const UPGRADE: &str = "argosd-upgrade";

/// Puts the update item in the app menu, after About and its line, off until the update line is
/// shown; only an installed package has it.
#[cfg(target_os = "macos")]
pub fn add_upgrade(app: &AppHandle<tauri::Wry>) -> Option<MenuItem<tauri::Wry>> {
    let menu = app.menu()?;
    let items = menu.items().ok()?;
    let first = items.first()?.as_submenu()?;
    let item = MenuItem::with_id(
        app,
        UPGRADE,
        argos_core::install::UPGRADE_ITEM,
        false,
        None::<&str>,
    )
    .ok()?;
    first.insert(&item, 2).ok()?;
    first
        .insert(&PredefinedMenuItem::separator(app).ok()?, 3)
        .ok()?;
    Some(item)
}

#[cfg(not(target_os = "macos"))]
pub fn add_upgrade(_app: &AppHandle<tauri::Wry>) -> Option<MenuItem<tauri::Wry>> {
    None
}

/// The app menu's remove item, his act from the window (`install::remove`): the shell acts on
/// it, never the page (`goes_to_page` says no).
pub const REMOVE: &str = "argos-remove";

/// Puts the remove item in the app menu, right after the update item and before its line, on
/// from the start; only an installed package has it.
#[cfg(target_os = "macos")]
pub fn add_remove(app: &AppHandle<tauri::Wry>) -> Option<MenuItem<tauri::Wry>> {
    let menu = app.menu()?;
    let items = menu.items().ok()?;
    let first = items.first()?.as_submenu()?;
    let item = MenuItem::with_id(
        app,
        REMOVE,
        argos_core::install::REMOVE_ITEM,
        true,
        None::<&str>,
    )
    .ok()?;
    first.insert(&item, 3).ok()?;
    Some(item)
}

#[cfg(not(target_os = "macos"))]
pub fn add_remove(_app: &AppHandle<tauri::Wry>) -> Option<MenuItem<tauri::Wry>> {
    None
}

/// Whether an item of the menu is the page's to act on; the others are Tauri's own.
pub fn goes_to_page(id: &str) -> bool {
    id == NEW_PROFILE.0
        || id == PAUSE
        || session_keys()
            .iter()
            .chain(profile_keys().iter())
            .chain(profile_ctrl_keys().iter())
            .any(|k| k.id == id)
}

fn item<R: Runtime>(app: &AppHandle<R>, key: SessionKey) -> tauri::Result<MenuItem<R>> {
    MenuItem::with_id(app, key.id, key.label, true, Some(key.accelerator))
}

/// Tauri's default menu (Quit, Edit's copy and paste, Window), with Sessões and Perfis before
/// Window and Help.
pub fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    #[cfg(not(target_os = "macos"))]
    return build_windows(app);
    #[allow(unreachable_code)]
    let menu = Menu::default(app)?;
    let sessions = sessions_menu(app)?;
    let profiles = Submenu::new(app, "Perfis", true)?;
    for (i, key) in profile_keys().into_iter().enumerate() {
        if i == 1 {
            profiles.append(&PredefinedMenuItem::separator(app)?)?;
        }
        profiles.append(&item(app, key)?)?;
    }
    let ctrl = Submenu::new(app, "Com ⌃⌘", true)?;
    for key in profile_ctrl_keys() {
        ctrl.append(&item(app, key)?)?;
    }
    profiles.append(&PredefinedMenuItem::separator(app)?)?;
    profiles.append(&ctrl)?;
    profiles.append(&PredefinedMenuItem::separator(app)?)?;
    profiles.append(&MenuItem::with_id(
        app,
        NEW_PROFILE.0,
        NEW_PROFILE.1,
        true,
        None::<&str>,
    )?)?;
    let at = menu.items()?.len().saturating_sub(2);
    menu.insert(&sessions, at)?;
    menu.insert(&profiles, at + 1)?;
    Ok(menu)
}

fn sessions_menu<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Submenu<R>> {
    let sessions = Submenu::new(app, "Sessões", true)?;
    for (i, key) in session_keys().into_iter().enumerate() {
        if i == 1 || i == 10 || key.id == "argos-pending" {
            sessions.append(&PredefinedMenuItem::separator(app)?)?;
        }
        sessions.append(&item(app, key)?)?;
    }
    #[cfg(target_os = "macos")]
    {
        sessions.append(&PredefinedMenuItem::separator(app)?)?;
        sessions.append(&MenuItem::with_id(
            app,
            PAUSE,
            pause_label(false),
            true,
            Some(PAUSE_ACCELERATOR),
        )?)?;
    }
    Ok(sessions)
}

/// The menu on Windows and Linux, in Portuguese: Arquivo (Fechar janela, Sair) and Sessões. No
/// Editar, whose Copiar would take Ctrl+C from Claude Code (copy and paste are the terminal's,
/// `clipboardKey` in the page), and no Perfis in a standalone build, which has none.
#[cfg(not(target_os = "macos"))]
fn build_windows<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let file = Submenu::new(app, "Arquivo", true)?;
    file.append(&PredefinedMenuItem::close_window(
        app,
        Some("Fechar janela"),
    )?)?;
    file.append(&PredefinedMenuItem::quit(app, Some("Sair"))?)?;
    let menu = Menu::new(app)?;
    menu.append(&file)?;
    menu.append(&sessions_menu(app)?)?;
    if !cfg!(feature = "standalone") {
        let profiles = Submenu::new(app, "Perfis", true)?;
        for key in profile_keys() {
            profiles.append(&item(app, key)?)?;
        }
        profiles.append(&PredefinedMenuItem::separator(app)?)?;
        profiles.append(&MenuItem::with_id(
            app,
            NEW_PROFILE.0,
            NEW_PROFILE.1,
            true,
            None::<&str>,
        )?)?;
        menu.append(&profiles)?;
    }
    Ok(menu)
}

/// An item of the Sessões or Perfis menu goes to the page; the other items are Tauri's own.
pub fn on_event<R: Runtime>(app: &AppHandle<R>, id: &str) {
    if goes_to_page(id) {
        let _ = app.emit(SESSION_KEY, id);
    }
}

#[cfg(test)]
mod tests {
    use muda::accelerator::{Accelerator, Code, Modifiers};

    use super::*;

    #[test]
    #[cfg(target_os = "macos")]
    fn the_window_keys_are_menu_accelerators() {
        let cmd = if cfg!(target_os = "macos") {
            Modifiers::META
        } else {
            Modifiers::CONTROL
        };
        let digits = [
            Code::Digit1,
            Code::Digit2,
            Code::Digit3,
            Code::Digit4,
            Code::Digit5,
            Code::Digit6,
            Code::Digit7,
            Code::Digit8,
            Code::Digit9,
        ];
        let mut expected = vec![(
            "new-session".to_string(),
            "Nova sessão".to_string(),
            Code::KeyN,
        )];
        expected.extend(digits.iter().enumerate().map(|(i, code)| {
            (
                format!("session-{}", i + 1),
                format!("Sessão {}", i + 1),
                *code,
            )
        }));
        let mut keys = session_keys();
        let map = keys.pop().expect("the last item is the company map");
        assert_eq!(
            (map.id.as_str(), map.label.as_str()),
            ("company-map", "Mapa da empresa")
        );
        let accelerator: Accelerator = map.accelerator.parse().expect("Cmd+Shift+M parses");
        assert!(accelerator.matches(cmd | Modifiers::SHIFT, Code::KeyM));
        let pending = keys.pop().expect("before it, the Pendências do Argos");
        assert_eq!(
            (pending.id.as_str(), pending.label.as_str()),
            ("argos-pending", "Pendências do Argos")
        );
        let accelerator: Accelerator = pending.accelerator.parse().expect("Cmd+Alt+P parses");
        assert!(accelerator.matches(cmd | Modifiers::ALT, Code::KeyP));
        let send_now = keys.pop().expect("before it, send now");
        assert_eq!(
            (send_now.id.as_str(), send_now.label.as_str()),
            ("send-now", "Enviar agora")
        );
        let accelerator: Accelerator = send_now.accelerator.parse().expect("Ctrl+Enter parses");
        assert!(accelerator.matches(Modifiers::CONTROL, Code::Enter));
        for (id, label, code) in [
            ("move-down", "Mover a sessão para baixo", Code::ArrowDown),
            ("move-up", "Mover a sessão para cima", Code::ArrowUp),
        ] {
            let key = keys.pop().expect("before it, the moves");
            assert_eq!((key.id.as_str(), key.label.as_str()), (id, label));
            let accelerator: Accelerator = key.accelerator.parse().expect("the move parses");
            assert!(accelerator.matches(cmd | Modifiers::ALT, code));
        }
        let toggle_rail = keys.pop().expect("before it, the rail");
        assert_eq!(
            (toggle_rail.id.as_str(), toggle_rail.label.as_str()),
            ("toggle-rail", "Esconder ou mostrar o trilho")
        );
        let accelerator: Accelerator = toggle_rail.accelerator.parse().expect("Cmd+B parses");
        assert!(accelerator.matches(cmd, Code::KeyB));
        let overview = keys.pop().expect("before it, Ver todas");
        assert_eq!(
            (overview.id.as_str(), overview.label.as_str()),
            ("toggle-overview", "Ver todas as sessões")
        );
        let accelerator: Accelerator = overview.accelerator.parse().expect("Cmd+Esc parses");
        assert!(accelerator.matches(cmd, Code::Escape));
        assert_eq!(keys.len(), expected.len());
        for (key, (id, label, code)) in keys.iter().zip(expected) {
            assert_eq!(
                (key.id.as_str(), key.label.as_str()),
                (id.as_str(), label.as_str())
            );
            // Tauri drops an accelerator that does not parse without a word: each one must.
            let accelerator: Accelerator = key
                .accelerator
                .parse()
                .unwrap_or_else(|e| panic!("{}: {e}", key.accelerator));
            assert!(accelerator.matches(cmd, code), "{}", key.accelerator);
        }
    }

    /// Windows and Linux: Ctrl with a digit for the rows, Ctrl+Shift for the rest, Ctrl+Enter to
    /// send, and never a bare Ctrl letter, which is Claude Code's.
    #[test]
    #[cfg(not(target_os = "macos"))]
    fn the_window_keys_are_ctrl_accelerators_off_the_mac() {
        let ctrl = Modifiers::CONTROL;
        let shift = Modifiers::CONTROL | Modifiers::SHIFT;
        let digits = [
            Code::Digit1,
            Code::Digit2,
            Code::Digit3,
            Code::Digit4,
            Code::Digit5,
            Code::Digit6,
            Code::Digit7,
            Code::Digit8,
            Code::Digit9,
        ];
        let mut expected = vec![("new-session", shift, Code::KeyN)];
        let rows: Vec<String> = (1..=9).map(|n| format!("session-{n}")).collect();
        expected.extend(
            rows.iter()
                .zip(digits)
                .map(|(id, code)| (id.as_str(), ctrl, code)),
        );
        expected.extend([
            ("toggle-overview", shift, Code::KeyO),
            ("toggle-rail", shift, Code::KeyB),
            ("move-up", shift, Code::ArrowUp),
            ("move-down", shift, Code::ArrowDown),
            ("send-now", ctrl, Code::Enter),
            ("argos-pending", shift, Code::KeyP),
            ("company-map", shift, Code::KeyM),
        ]);
        let keys = session_keys();
        // One key, one item, with the profiles' (argos-windows, 26/11: Ctrl+Shift+P was both the
        // Pendências do Argos and the next profile).
        let every: Vec<Accelerator> = keys
            .iter()
            .chain(profile_keys().iter())
            .map(|k| k.accelerator.parse().expect("each parses"))
            .collect();
        for (i, a) in every.iter().enumerate() {
            assert!(!every[i + 1..].contains(a), "{a:?} twice");
            // Never Ctrl+Alt: the AltGr of an ABNT2 keyboard.
            assert!(!a.modifiers().contains(Modifiers::ALT), "{a:?}");
        }
        assert_eq!(keys.len(), expected.len());
        for (key, (id, mods, code)) in keys.iter().zip(expected) {
            assert_eq!(key.id, id);
            let accelerator: Accelerator = key
                .accelerator
                .parse()
                .unwrap_or_else(|e| panic!("{}: {e}", key.accelerator));
            assert!(accelerator.matches(mods, code), "{}", key.accelerator);
        }
    }

    #[test]
    fn the_profile_keys_are_their_own_menu() {
        let cmd = if cfg!(target_os = "macos") {
            Modifiers::META
        } else {
            Modifiers::CONTROL
        };
        let digits = [
            Code::Digit1,
            Code::Digit2,
            Code::Digit3,
            Code::Digit4,
            Code::Digit5,
            Code::Digit6,
            Code::Digit7,
            Code::Digit8,
            Code::Digit9,
        ];
        let mut keys = profile_keys().into_iter();
        let next = keys.next().expect("first, the next profile");
        assert_eq!(
            (next.id.as_str(), next.label.as_str()),
            ("switch-profile", "Próximo perfil")
        );
        let accelerator: Accelerator = next.accelerator.parse().expect("Cmd+Shift+P parses");
        // Off the Mac, Ctrl+Shift+P is the Pendências do Argos': the next profile is Ctrl+Shift+F.
        let letter = if cfg!(target_os = "macos") {
            Code::KeyP
        } else {
            Code::KeyF
        };
        assert!(accelerator.matches(cmd | Modifiers::SHIFT, letter));
        let rest: Vec<_> = keys.collect();
        assert_eq!(rest.len(), 9);
        for (n, (key, code)) in rest.iter().zip(digits).enumerate() {
            assert_eq!(
                (key.id.as_str(), key.label.as_str()),
                (
                    format!("profile-{}", n + 1).as_str(),
                    format!("Perfil {}", n + 1).as_str()
                )
            );
            // Shift and Cmd together: Cmd and the digit alone is a session's.
            assert!(key.accelerator.contains("+Shift+"), "{}", key.accelerator);
            let accelerator: Accelerator = key
                .accelerator
                .parse()
                .unwrap_or_else(|e| panic!("{}: {e}", key.accelerator));
            assert!(
                accelerator.matches(cmd | Modifiers::SHIFT, code),
                "{}",
                key.accelerator
            );
        }
        // Ctrl+Cmd+1…9 too, in their submenu (his choice of 13/11).
        let ctrl = profile_ctrl_keys();
        assert_eq!(ctrl.len(), 9);
        for (n, (key, code)) in ctrl.iter().zip(digits).enumerate() {
            assert_eq!(
                (key.id.as_str(), key.label.as_str()),
                (
                    format!("profile-ctrl-{}", n + 1).as_str(),
                    format!("Perfil {}", n + 1).as_str()
                )
            );
            // Ctrl and Cmd together, said in the string too, since off macOS Cmd is Ctrl.
            assert!(key.accelerator.starts_with("Ctrl+"), "{}", key.accelerator);
            let accelerator: Accelerator = key
                .accelerator
                .parse()
                .unwrap_or_else(|e| panic!("{}: {e}", key.accelerator));
            assert!(
                accelerator.matches(cmd | Modifiers::CONTROL, code),
                "{}",
                key.accelerator
            );
        }
        // One id, one menu: the page reads the menus by the same event.
        let sessions: Vec<String> = session_keys().into_iter().map(|k| k.id).collect();
        assert!(
            profile_keys()
                .iter()
                .chain(ctrl.iter())
                .all(|k| !sessions.contains(&k.id))
        );
        let profiles: Vec<String> = profile_keys().into_iter().map(|k| k.id).collect();
        assert!(ctrl.iter().all(|k| !profiles.contains(&k.id)));
    }

    #[test]
    fn the_update_and_remove_items_never_go_to_the_page() {
        // Mutation: either one in `goes_to_page` -> a page could reach a restart or a removal.
        assert_ne!(UPGRADE, REMOVE);
        assert!(!goes_to_page(UPGRADE));
        assert!(!goes_to_page(REMOVE));
    }

    #[test]
    fn the_pause_item_goes_to_the_page_by_the_id_it_reads_with_its_own_key() {
        // Mutation: left out of `goes_to_page` -> the item does nothing. The page reads the id in
        // `menuKeyAction` (`src/lib/keys.ts`).
        assert_eq!(PAUSE, "pause-sessions");
        assert!(goes_to_page(PAUSE));
        assert_eq!(pause_label(false), "Pausar todas as sessões");
        assert_eq!(pause_label(true), "Retomar as sessões pausadas");
        let cmd = if cfg!(target_os = "macos") {
            Modifiers::META
        } else {
            Modifiers::CONTROL
        };
        let accelerator: Accelerator = PAUSE_ACCELERATOR.parse().expect("Shift+Cmd+. parses");
        assert!(accelerator.matches(cmd | Modifiers::SHIFT, Code::Period));
        // No other item of the menus has it.
        assert!(
            session_keys()
                .iter()
                .chain(profile_keys().iter())
                .chain(profile_ctrl_keys().iter())
                .all(|k| k.id != PAUSE
                    && k.accelerator.parse::<Accelerator>().ok() != Some(accelerator))
        );
    }

    #[test]
    fn novo_perfil_goes_to_the_page_by_the_id_it_reads() {
        // Mutation: left out of `goes_to_page` -> the item does nothing. The page reads the id in
        // `menuKeyAction` (`src/lib/keys.ts`).
        assert_eq!(NEW_PROFILE, ("new-profile", "Novo perfil…"));
        assert!(goes_to_page("new-profile"));
        assert!(goes_to_page("new-session"));
        assert!(!goes_to_page("quit"));
        assert!(
            session_keys()
                .iter()
                .chain(profile_keys().iter())
                .chain(profile_ctrl_keys().iter())
                .all(|k| k.id != NEW_PROFILE.0)
        );
    }
}
