//! Desktop launcher: no additional console window on Windows.
//! The normal koral executable retains CLI/stdout and shell wait semantics.
#![cfg_attr(windows, windows_subsystem = "windows")]
include!("main.rs");
