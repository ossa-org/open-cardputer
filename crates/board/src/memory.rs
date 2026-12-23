//! The line of the log that tells how much memory is left, every few seconds.

/// What the heap and the stacks have left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Memory {
    pub free: usize,
    pub largest: usize,
    pub lowest: usize,
    pub stacks: Vec<(&'static str, usize)>,
}

impl Memory {
    /// The line, with the bytes left on the stack of each thread at its worst.
    pub fn line(&self) -> String {
        let mut line = format!(
            "mem free={} largest={} lowest={}",
            self.free, self.largest, self.lowest
        );
        for (name, left) in &self.stacks {
            line.push_str(&format!(" {name}={left}"));
        }
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_has_the_heap_and_the_stacks() {
        let memory = Memory {
            free: 123_456,
            largest: 65_536,
            lowest: 100_000,
            stacks: vec![("ui", 4096), ("net", 2048)],
        };
        assert_eq!(
            memory.line(),
            "mem free=123456 largest=65536 lowest=100000 ui=4096 net=2048"
        );
    }

    #[test]
    fn without_stacks_it_ends_at_the_heap() {
        let memory = Memory {
            free: 1,
            largest: 1,
            lowest: 1,
            stacks: Vec::new(),
        };
        assert_eq!(memory.line(), "mem free=1 largest=1 lowest=1");
    }
}
