use std::process::ExitCode;

use argosd::cli;
use tokio::sync::watch;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let paths = match argosd::Paths::from_env() {
        Ok(paths) => paths,
        Err(e) => {
            eprintln!("argosd: {e}");
            return ExitCode::from(1);
        }
    };
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => serve(paths),
        ["status"] => cli::status(&paths.home),
        ["list", ..] => cli::list(&paths.home, &args[1..]),
        ["open-central"] => cli::open_central(&paths.home, None),
        ["open-central", profile] => cli::open_central(&paths.home, Some(profile)),
        ["open", ..] => cli::open(&paths.home, &args[1..]),
        ["show", key] => cli::show(&paths.home, key),
        ["end", ..] => cli::end(&paths.home, &args[1..]),
        ["screen", ..] => cli::screen_cmd(&paths.home, &args[1..]),
        ["raw", target] => cli::raw_cmd(&paths.home, target),
        ["turn", ..] => cli::turn(&paths.home, &args[1..]),
        ["send", ..] => cli::send_from_session(&paths.home, &args[1..]),
        ["fronts"] => cli::fronts(&paths.home),
        ["drain"] => cli::drain(&paths.home),
        ["watch", "report"] => cli::watch_report(&paths.home),
        ["vaga", ..] => cli::vaga(&paths.home, &args[1..]),
        ["fila"] => cli::fila(&paths.home),
        ["profiles", ..] => cli::profiles(&paths.home, &args[1..]),
        ["pending", ..] => cli::pending_cmd(&paths.home, &args[1..]),
        ["ask", ..] => cli::ask(&paths.home, &args[1..]),
        ["state", ..] => cli::state(&paths.state_dir, &args[1..]),
        ["mcp"] => argosd::mcp::serve(&paths.home, &paths.user_home),
        #[cfg(target_os = "macos")]
        ["upgrade"] => cli::upgrade(&paths.home, &paths.user_home),
        #[cfg(windows)]
        ["launch"] => argosd::trampoline::run(),
        _ => cli::usage(),
    }
}

fn serve(paths: argosd::Paths) -> ExitCode {
    // Nothing turns it off from inside: launchd stops the process, and the sessions close with it.
    let (_keep, shutdown) = watch::channel(false);
    match argosd::run(paths, shutdown) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}
