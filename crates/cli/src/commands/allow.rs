use super::forget;
use crate::terminal::{done, fail, folder};
use std::process::ExitCode;
use whystack_engine::{self as engine, mode::Allow};

pub fn run(args: &[String]) -> ExitCode {
    let yes = args.iter().any(|a| a == "--yes");
    let args: Vec<String> = args.iter().filter(|a| *a != "--yes").cloned().collect();
    let domain = args.first().cloned().unwrap_or_default();
    if !whystack_stack::text_checks::is_domain(&domain) {
        return fail(&format!("not a domain: {domain}"), 2);
    }
    let dir = match folder(args.get(1).map(String::as_str)) {
        Ok(d) => d,
        Err(e) => return fail(&e, 1),
    };
    forget(false);
    done(engine::apply(&Allow { domain, dir, yes }, None))
}
