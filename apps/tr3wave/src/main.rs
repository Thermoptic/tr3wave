//! tr3wave: a Winamp-style skinnable audio player for macOS, Linux and Windows.

// A window program on Windows, so none opens a console of its own; output
// for the command line goes to the console it was started from.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod bar;
mod cli;
mod clipboard;
mod devcopy;
mod dialogs;
mod edition;
mod fileinfo;
mod filetypes;
mod find;
#[cfg(target_os = "macos")]
mod finder;
mod folderedit;
mod foldertree;
mod font;
#[allow(dead_code)] // used from step 2 of BUILDPLAN.md
mod gfx;
mod history;
mod hold;
mod hotkeys;
mod ipc;
mod keymap;
mod library;
mod logo;
mod media;
mod menu;
mod model;
mod panels;
mod pen;
mod platform;
mod scale;
mod scan;
mod shell;
mod shellbar;
mod shellmenu;
mod shellpanel;
mod shellplaylist;
mod shellwin;
#[allow(dead_code)] // used from step 2 of BUILDPLAN.md
mod theme;
mod visualizer;
mod widgets;

fn main() {
    #[cfg(windows)]
    platform::use_parent_console();
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let opts = match cli::parse(std::env::args().skip(1)) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("tr3wave: {e}");
            std::process::exit(2);
        }
    };
    if opts.help {
        print!("{}", cli::HELP);
        return;
    }
    if opts.version {
        println!("{}", edition::version_line());
        return;
    }
    if let Some(dir) = &opts.render {
        match shell::render_all(dir) {
            Ok(()) => println!("rendered to {}", dir.display()),
            Err(e) => {
                eprintln!("tr3wave: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    if let Err(e) = shellwin::run(&opts) {
        eprintln!("tr3wave: {e}");
        std::process::exit(1);
    }
}
