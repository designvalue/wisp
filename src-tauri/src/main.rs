// Release builds on Windows have no console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // The same executable doubles as the speech engine worker process.
    if std::env::args().nth(1).as_deref() == Some(wisp_lib::WORKER_ARG) {
        std::process::exit(wisp_lib::worker_main());
    }
    // `wisp --mcp`: the MCP server an AI app starts (off until the user allows it).
    if std::env::args().nth(1).as_deref() == Some(wisp_lib::MCP_ARG) {
        std::process::exit(wisp_lib::mcp_main());
    }
    wisp_lib::run()
}
