use crate::terminal::{fail, say};
use std::io::IsTerminal;
use std::process::ExitCode;
use whystack_health::home::make_home::Kind;

fn parse(args: &[String]) -> Result<Option<Kind>, String> {
    let mut kind = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--default" => kind = Some(Kind::Default),
            "--empty" => kind = Some(Kind::Empty),
            "--from" => {
                i += 1;
                let from = args.get(i).filter(|f| !f.is_empty());
                kind = Some(Kind::From(from.ok_or("--from needs a git URL or a folder")?.clone()));
            }
            other => return Err(format!("unknown option {other}")),
        }
        i += 1;
    }
    Ok(kind)
}

pub fn run(args: &[String]) -> ExitCode {
    let kind = match parse(args) {
        Ok(Some(kind)) => kind,
        Ok(None) if std::io::stdin().is_terminal() => {
            print!("Use the default stack? It has roles such as engineering, design, and marketing. [Y/n] ");
            let _ = std::io::Write::flush(&mut std::io::stdout());
            let mut reply = String::new();
            let _ = std::io::stdin().read_line(&mut reply);
            if reply.trim_start().starts_with(['n', 'N']) { Kind::Empty } else { Kind::Default }
        }
        Ok(None) => return fail("pick a stack: --default, --empty, or --from <git URL or folder>", 2),
        Err(e) => return fail(&e, 2),
    };
    match whystack_health::home::make_home::init(kind) {
        Ok(said) => {
            said.iter().for_each(|line| say(line));
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e, 1),
    }
}
