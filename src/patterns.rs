const MAX_EVENTS: usize = 64;

#[derive(Debug)]
enum Node {
    Note(Option<i32>),
    Group(Vec<Node>),
    Alternate(Vec<Node>),
    Repeat(Box<Node>, usize),
}

struct Parser {
    tokens: Vec<String>,
    position: usize,
}

impl Parser {
    fn group(&mut self, closing: Option<&str>, depth: usize) -> Result<Vec<Node>, String> {
        if depth > 16 {
            return Err("Tidal patterns may nest at most 16 levels".into());
        }
        let mut nodes = Vec::new();
        while let Some(token) = self.tokens.get(self.position).cloned() {
            self.position += 1;
            if token == "]" || token == ">" {
                if closing == Some(token.as_str()) && !nodes.is_empty() {
                    return Ok(nodes);
                }
                return Err("Empty or mismatched Tidal group".into());
            }
            let mut node = match token.as_str() {
                "[" => Node::Group(self.group(Some("]"), depth + 1)?),
                "<" => Node::Alternate(self.group(Some(">"), depth + 1)?),
                "~" => Node::Note(None),
                "*" => return Err("Tidal repetition must follow a note or group".into()),
                note => {
                    let degree = note
                        .parse::<i32>()
                        .map_err(|_| format!("Unsupported Tidal token: {note}"))?;
                    if !(-28..=28).contains(&degree) {
                        return Err("Tidal notes must be scale degrees from -28 to 28".into());
                    }
                    Node::Note(Some(degree))
                }
            };
            if self
                .tokens
                .get(self.position)
                .is_some_and(|token| token == "*")
            {
                self.position += 1;
                let count = self
                    .tokens
                    .get(self.position)
                    .ok_or("Missing Tidal repetition count")?
                    .parse::<usize>()
                    .map_err(|_| "Tidal repetition count must be an integer")?;
                if !(1..=16).contains(&count) {
                    return Err("Tidal repetition count must be from 1 to 16".into());
                }
                self.position += 1;
                node = Node::Repeat(Box::new(node), count);
            }
            nodes.push(node);
            if nodes.len() > MAX_EVENTS {
                return Err("Tidal pattern contains too many events".into());
            }
        }
        if closing.is_some() || nodes.is_empty() {
            return Err("Empty or unclosed Tidal group".into());
        }
        Ok(nodes)
    }
}

fn period(node: &Node) -> Result<usize, String> {
    fn lcm(a: usize, b: usize) -> Result<usize, String> {
        let (mut x, mut y) = (a, b);
        while y != 0 {
            (x, y) = (y, x % y);
        }
        let result = a / x * b;
        if result > 16 {
            Err("Tidal alternation period exceeds 16 cycles".into())
        } else {
            Ok(result)
        }
    }
    match node {
        Node::Note(_) => Ok(1),
        Node::Repeat(node, _) => period(node),
        Node::Group(nodes) => nodes
            .iter()
            .try_fold(1, |acc, node| lcm(acc, period(node)?)),
        Node::Alternate(nodes) => {
            let nested = nodes
                .iter()
                .try_fold(1, |acc, node| lcm(acc, period(node)?))?;
            let result = nested * nodes.len();
            if result > 16 {
                Err("Tidal alternation period exceeds 16 cycles".into())
            } else {
                Ok(result)
            }
        }
    }
}

fn expand(
    node: &Node,
    cycle: usize,
    duration: f64,
    notes: &mut Vec<Option<i32>>,
    durations: &mut Vec<f64>,
) -> Result<(), String> {
    match node {
        Node::Note(note) => {
            if notes.len() == MAX_EVENTS || duration < 1.0 / 1024.0 {
                return Err(
                    "Tidal expansion exceeds 64 events or has durations below 1/1024".into(),
                );
            }
            notes.push(*note);
            durations.push(duration);
        }
        Node::Group(nodes) => {
            for node in nodes {
                expand(node, cycle, duration / nodes.len() as f64, notes, durations)?;
            }
        }
        Node::Alternate(nodes) => {
            expand(
                &nodes[cycle % nodes.len()],
                cycle / nodes.len(),
                duration,
                notes,
                durations,
            )?;
        }
        Node::Repeat(node, count) => {
            for _ in 0..*count {
                expand(node, cycle, duration / *count as f64, notes, durations)?;
            }
        }
    }
    Ok(())
}

pub fn tidal(source: &str, cycle_duration: f64) -> Result<(Vec<Option<i32>>, Vec<f64>), String> {
    if source.len() > 2048
        || !cycle_duration.is_finite()
        || !(1.0 / 64.0..=16.0).contains(&cycle_duration)
    {
        return Err(
            "Tidal patterns must be at most 2048 bytes with a cycle duration from 1/64 to 16"
                .into(),
        );
    }
    let mut tokens = Vec::new();
    let mut current = String::new();
    for ch in source.chars().chain(std::iter::once(' ')) {
        if ch.is_whitespace() || "[]<>*".contains(ch) {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
            if !ch.is_whitespace() {
                tokens.push(ch.to_string());
            }
        } else {
            current.push(ch);
        }
    }
    let mut parser = Parser {
        tokens,
        position: 0,
    };
    let root = Node::Group(parser.group(None, 0)?);
    let mut notes = Vec::new();
    let mut durations = Vec::new();
    for cycle in 0..period(&root)? {
        expand(&root, cycle, cycle_duration, &mut notes, &mut durations)?;
    }
    Ok((notes, durations))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subdivisions_repetitions_rests_and_alternation_preserve_cycle_duration() {
        let (notes, durations) = tidal("0 [2 4] ~ <7 9>*2", 1.0).unwrap();
        assert_eq!(
            notes,
            [
                Some(0),
                Some(2),
                Some(4),
                None,
                Some(7),
                Some(7),
                Some(0),
                Some(2),
                Some(4),
                None,
                Some(9),
                Some(9)
            ]
        );
        assert_eq!(durations.iter().sum::<f64>(), 2.0);
        assert_eq!(durations[1], 1.0 / 8.0);
    }

    #[test]
    fn malformed_and_unbounded_patterns_are_errors() {
        for source in [
            "",
            "[]",
            "[0",
            "0]",
            "0*0",
            "0*100",
            "hello",
            "29",
            "[[0*16]*16]*16",
            "<0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16>",
        ] {
            assert!(tidal(source, 1.0).is_err(), "{source}");
        }
    }
}
