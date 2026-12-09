pub fn shell_commands(text: &str) -> Vec<Vec<String>> {
    let mut commands = vec![Vec::new()];
    let mut word = String::new();
    let mut started = false;
    let mut chars = text.chars().peekable();
    let end_word = |commands: &mut Vec<Vec<String>>, word: &mut String, started: &mut bool| {
        if *started {
            commands.last_mut().into_iter().for_each(|c| c.push(std::mem::take(word)));
        }
        *started = false;
    };
    let end_command = |commands: &mut Vec<Vec<String>>| {
        if commands.last().is_some_and(|c| !c.is_empty()) {
            commands.push(Vec::new());
        }
    };
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                word.extend(chars.next().filter(|n| *n != '\n'));
                started = true;
            }
            '\'' => {
                word.extend(chars.by_ref().take_while(|n| *n != '\''));
                started = true;
            }
            '"' => {
                while let Some(n) = chars.next() {
                    match n {
                        '"' => break,
                        '\\' if chars.peek().is_some_and(|e| "$`\"\\\n".contains(*e)) => word.extend(chars.next().filter(|e| *e != '\n')),
                        _ => word.push(n),
                    }
                }
                started = true;
            }
            '$' if chars.peek() == Some(&'(') => {
                chars.next();
                end_word(&mut commands, &mut word, &mut started);
                end_command(&mut commands);
            }
            ';' | '&' | '|' | '(' | ')' | '`' | '\n' => {
                end_word(&mut commands, &mut word, &mut started);
                end_command(&mut commands);
            }
            c if c.is_whitespace() => end_word(&mut commands, &mut word, &mut started),
            c => {
                word.push(c);
                started = true;
            }
        }
    }
    end_word(&mut commands, &mut word, &mut started);
    commands.retain(|c| !c.is_empty());
    commands
}

#[cfg(test)]
mod tests {
    use super::shell_commands;

    #[test]
    fn splits_shell_text_into_commands_and_words() {
        assert_eq!(shell_commands("curl -d 'event=done;' -b sid=abc x"), [["curl", "-d", "event=done;", "-b", "sid=abc", "x"]]);
        assert_eq!(shell_commands("reply=$(curl -b sid=abc x)"), [vec!["reply="], vec!["curl", "-b", "sid=abc", "x"]]);
        assert_eq!(shell_commands("command -v curl && git checkout -b r=n"), [vec!["command", "-v", "curl"], vec!["git", "checkout", "-b", "r=n"]]);
        assert_eq!(shell_commands(r#"cat /w/My\ Stack/a "/b/c \"d\"" ''"#), [["cat", "/w/My Stack/a", "/b/c \"d\"", ""]]);
    }
}
