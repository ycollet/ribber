const MAX_EVENTS: usize = 64;

#[derive(Debug)]
enum Node {
    Note(Option<i32>),
    Group(Vec<Node>),
    Alternate(Vec<Node>),
    Repeat(Box<Node>, usize),
    Parallel(Vec<Node>),
}

struct Parser {
    tokens: Vec<String>,
    position: usize,
    drum: Option<(usize, usize)>,
    degree_limit: i32,
}

impl Parser {
    fn group(&mut self, closing: Option<&str>, depth: usize) -> Result<Vec<Node>, String> {
        if depth > 16 {
            return Err("Tidal patterns may nest at most 16 levels".into());
        }
        let mut nodes = Vec::new();
        let mut branches = Vec::new();
        while let Some(token) = self.tokens.get(self.position).cloned() {
            self.position += 1;
            if token == "]" || token == ">" {
                if closing == Some(token.as_str()) && !nodes.is_empty() {
                    if !branches.is_empty() {
                        branches.push(Node::Group(nodes));
                        return Ok(vec![Node::Parallel(branches)]);
                    }
                    return Ok(nodes);
                }
                return Err("Empty or mismatched Tidal group".into());
            }
            if token == "," {
                if closing != Some("]") || nodes.is_empty() || self.drum.is_none() {
                    return Err(
                        "Parallel groups require nonempty Drums patterns inside brackets".into(),
                    );
                }
                branches.push(Node::Group(std::mem::take(&mut nodes)));
                continue;
            }
            let mut node = match token.as_str() {
                "[" => Node::Group(self.group(Some("]"), depth + 1)?),
                "<" => Node::Alternate(self.group(Some(">"), depth + 1)?),
                "~" => Node::Note(None),
                "*" => return Err("Tidal repetition must follow a note or group".into()),
                note => {
                    if let Some((drum, count)) = self.drum {
                        let instrument = match note {
                            "kd" => 0,
                            "sd" | "sn" => 1,
                            "hh" | "ch" => 2,
                            "oh" => 3,
                            "cp" => 4,
                            "cb" => 5,
                            _ => return Err(format!("Unsupported drum token: {note}")),
                        };
                        if instrument >= count {
                            return Err(format!("Drum token is unavailable in this kit: {note}"));
                        }
                        Node::Note(if instrument == drum { Some(0) } else { None })
                    } else {
                        let degree = note
                            .parse::<i32>()
                            .map_err(|_| format!("Unsupported Tidal token: {note}"))?;
                        if !(-self.degree_limit..=self.degree_limit).contains(&degree) {
                            return Err(format!(
                                "Tidal notes must be scale degrees from -{} to {}",
                                self.degree_limit, self.degree_limit
                            ));
                        }
                        Node::Note(Some(degree))
                    }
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
        Node::Group(nodes) | Node::Parallel(nodes) => nodes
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
        Node::Parallel(nodes) => {
            let mut events = Vec::new();
            for node in nodes {
                let mut values = Vec::new();
                let mut lengths = Vec::new();
                expand(node, cycle, duration, &mut values, &mut lengths)?;
                let mut at = 0.0;
                for (value, length) in values.into_iter().zip(lengths) {
                    events.push((at, value));
                    at += length;
                }
            }
            events.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut merged: Vec<(f64, Option<i32>)> = Vec::new();
            for (at, value) in events {
                if let Some(last) = merged.last_mut()
                    && (last.0 - at).abs() < 1e-10
                {
                    if value.is_some() {
                        last.1 = value;
                    }
                } else {
                    merged.push((at, value));
                }
            }
            for (index, (at, value)) in merged.iter().enumerate() {
                let end = merged.get(index + 1).map_or(duration, |event| event.0);
                expand(&Node::Note(*value), cycle, end - at, notes, durations)?;
            }
        }
    }
    Ok(())
}

pub fn tidal(source: &str, cycle_duration: f64) -> Result<(Vec<Option<i32>>, Vec<f64>), String> {
    tidal_with_limit(source, cycle_duration, 28)
}

pub fn tidal_with_limit(
    source: &str,
    cycle_duration: f64,
    degree_limit: i32,
) -> Result<(Vec<Option<i32>>, Vec<f64>), String> {
    if !(1..=128).contains(&degree_limit) {
        return Err("Tidal degree limit must be from 1 to 128".into());
    }
    parse(source, cycle_duration, None, degree_limit)
}

pub fn drum_tidal(
    source: &str,
    cycle_duration: f64,
    drum: usize,
) -> Result<(Vec<Option<i32>>, Vec<f64>), String> {
    drum_tidal_with_kit(source, cycle_duration, drum, 4)
}
pub(crate) fn drum_tidal_with_kit(
    source: &str,
    cycle_duration: f64,
    drum: usize,
    count: usize,
) -> Result<(Vec<Option<i32>>, Vec<f64>), String> {
    if ![4, 6].contains(&count) || drum >= count {
        return Err("Drum track is outside its kit".into());
    }
    parse(source, cycle_duration, Some((drum, count)), 28)
}

fn parse(
    source: &str,
    cycle_duration: f64,
    drum: Option<(usize, usize)>,
    degree_limit: i32,
) -> Result<(Vec<Option<i32>>, Vec<f64>), String> {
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
        if ch.is_whitespace() || "[]<>*,".contains(ch) {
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
        drum,
        degree_limit,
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
    fn t15_open_hats_and_electronic_tracks_share_parallel_tidal_boundaries() {
        let source = "[kd,oh] [sd,cp,cb]";
        let (kick, timing) = drum_tidal_with_kit(source, 1.0, 0, 6).unwrap();
        assert_eq!(kick, [Some(0), None]);
        for index in [1, 3, 4, 5] {
            let (notes, durations) = drum_tidal_with_kit(source, 1.0, index, 6).unwrap();
            assert_eq!(durations, timing);
            assert_eq!(
                notes,
                if index == 3 {
                    vec![Some(0), None]
                } else {
                    vec![None, Some(0)]
                }
            );
        }
        assert!(drum_tidal("[kd,cp]", 1.0, 0).is_err());
        assert_eq!(drum_tidal("ch oh", 1.0, 3).unwrap().0, [None, Some(0)]);
    }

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

    #[test]
    fn drum_groups_trigger_parallel_voices_on_the_same_boundaries() {
        let source = "kd [kd, sd] kd [kd, sd]";
        let (kick, durations) = drum_tidal(source, 1.0, 0).unwrap();
        let (snare, snare_durations) = drum_tidal(source, 1.0, 1).unwrap();
        assert_eq!(kick, [Some(0); 4]);
        assert_eq!(snare, [None, Some(0), None, Some(0)]);
        assert_eq!(durations, [0.25; 4]);
        assert_eq!(snare_durations, durations);
        let (hat, _) = drum_tidal(source, 1.0, 2).unwrap();
        assert!(hat.iter().all(Option::is_none));
        let (_, durations) = drum_tidal("[kd sd, kd]", 1.0, 0).unwrap();
        assert_eq!(durations, [0.5, 0.5]);
        for source in ["[kd,]", "[,sd]", "kd,sd", "[kd", "unknown", "[kd, sd]*0"] {
            assert!(drum_tidal(source, 1.0, 0).is_err(), "{source}");
        }
    }
}
