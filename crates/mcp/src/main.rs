use std::process::ExitCode;
use whystack_health::programs::program_versions::{self, MCP};
use whystack_stack::find_stack;

fn fail(text: &str, code: u8) -> ExitCode {
    eprintln!("{MCP}: {text}");
    ExitCode::from(code)
}

fn main() -> ExitCode {
    if whystack_base::refuse_test_build(MCP) {
        return ExitCode::from(1);
    }
    whystack_projects::project::use_mode_source(whystack_engine::mode::project_list::projects);
    let mut write = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--write" => write = true,
            "--version" => {
                println!("{}", program_versions::line(MCP, program_versions::VERSION));
                return ExitCode::SUCCESS;
            }
            other => return fail(&format!("unknown option {other}"), 2),
        }
    }
    let exe = std::env::current_exe().unwrap_or_default();
    match find_stack::cli_root(&exe) {
        Ok(root) => find_stack::set_root(&root),
        Err(e) => return fail(&e, 1),
    }
    match whystack_mcp::serve(write) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => fail(&format!("the MCP server stopped: {e}"), 1),
    }
}
