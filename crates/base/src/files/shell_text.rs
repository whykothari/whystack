use std::mem::take;

struct Words {
    out: Vec<Vec<String>>,
    command: Vec<String>,
    word: String,
    started: bool,
}

impl Words {
    fn end_word(&mut self) {
        if self.started {
            self.command.push(take(&mut self.word));
        }
        self.started = false;
    }

    fn end_command(&mut self) {
        self.end_word();
        if !self.command.is_empty() {
            self.out.push(take(&mut self.command));
        }
    }

    fn push(&mut self, c: char) {
        self.word.push(c);
        self.started = true;
    }
}

pub fn shell_commands(text: &str) -> Vec<Vec<String>> {
    let mut w = Words { out: Vec::new(), command: Vec::new(), word: String::new(), started: false };
    let mut outer: Vec<(char, Vec<String>, String, bool)> = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => chars.next().filter(|n| *n != '\n').into_iter().for_each(|n| w.push(n)),
            '\'' => {
                w.started = true;
                chars.by_ref().take_while(|n| *n != '\'').for_each(|n| w.push(n));
            }
            '"' => {
                w.started = true;
                while let Some(n) = chars.next() {
                    match n {
                        '"' => break,
                        '\\' if chars.peek().is_some_and(|e| "$`\"\\\n".contains(*e)) => {
                            chars.next().filter(|e| *e != '\n').into_iter().for_each(|e| w.push(e))
                        }
                        _ => w.push(n),
                    }
                }
            }
            ')' | '`' if outer.last().is_some_and(|(open, ..)| *open == if c == ')' { '(' } else { '`' }) => {
                w.end_command();
                let (_, command, word, started) = outer.pop().unwrap_or_default();
                (w.command, w.word, w.started) = (command, word, started);
            }
            '$' | '`' if c == '`' || chars.peek() == Some(&'(') => {
                if c == '$' {
                    chars.next();
                }
                outer.push((if c == '$' { '(' } else { '`' }, take(&mut w.command), take(&mut w.word), true));
                w.started = false;
            }
            '(' => {
                w.end_word();
                outer.push(('(', take(&mut w.command), String::new(), false));
            }
            ';' | '&' | '|' | ')' | '\n' => w.end_command(),
            c if c.is_whitespace() => w.end_word(),
            c => w.push(c),
        }
    }
    w.end_command();
    while let Some((_, command, word, started)) = outer.pop() {
        (w.command, w.word, w.started) = (command, word, started);
        w.end_command();
    }
    w.out
}

#[cfg(test)]
mod tests {
    use super::shell_commands;

    #[test]
    fn splits_shell_text_into_commands_and_words() {
        assert_eq!(
            shell_commands("curl -d 'event=done;' -b sid=abc x"),
            [["curl", "-d", "event=done;", "-b", "sid=abc", "x"]]
        );
        assert_eq!(shell_commands("reply=$(curl -b sid=abc x)"), [vec!["curl", "-b", "sid=abc", "x"], vec!["reply="]]);
        assert_eq!(
            shell_commands("curl -d $(date +%s) -b sid=abc x"),
            [vec!["date", "+%s"], vec!["curl", "-d", "", "-b", "sid=abc", "x"]]
        );
        assert_eq!(
            shell_commands("curl -d `date` -b \\\n  sid=abc x"),
            [vec!["date"], vec!["curl", "-d", "", "-b", "sid=abc", "x"]]
        );
        assert_eq!(
            shell_commands("command -v curl && git checkout -b r=n"),
            [vec!["command", "-v", "curl"], vec!["git", "checkout", "-b", "r=n"]]
        );
        assert_eq!(shell_commands("(cd a; cat b) | wc"), [vec!["cd", "a"], vec!["cat", "b"], vec!["wc"]]);
        assert_eq!(
            shell_commands(r#"cat /w/My\ Stack/a "/b/c \"d\"" ''"#),
            [["cat", "/w/My Stack/a", "/b/c \"d\"", ""]]
        );
    }
}
