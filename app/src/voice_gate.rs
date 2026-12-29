//! Split completed sentences from a growing transcript without executing them twice.
#[derive(Default)]
pub struct VoiceGate { committed: String, invalid: bool }

impl VoiceGate {
    /// Partials can commit only a sentence followed by more speech. A final
    /// transcript commits the remainder. A corrected prefix is not replayed.
    pub fn consume(&mut self, text: &str, final_chunk: bool) -> Result<Vec<String>, ()> {
        let text = text.trim();
        if self.invalid || !text.starts_with(&self.committed) {
            self.invalid = true;
            if final_chunk { *self = Self::default(); }
            return Err(());
        }
        let start=self.committed.len();
        let remainder=&text[start..];
        let mut end=0;
        for (i,c) in remainder.char_indices() {
            if matches!(c, '.' | '?' | '!') {
                let after=i+c.len_utf8();
                let following=&remainder[after..];
                if following.chars().next().is_some_and(char::is_whitespace) && !following.trim().is_empty() { end=after; }
            }
        }
        if final_chunk { end=remainder.len(); }
        let mut ready=Vec::new();
        if end>0 {
            let phrase=remainder[..end].trim();
            if !phrase.is_empty() { ready.push(phrase.to_string()); }
            self.committed=text[..start+end].to_string();
        }
        if final_chunk { *self=Self::default(); }
        Ok(ready)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn sends_complete_prefix_and_only_final_remainder() {
        let mut gate=VoiceGate::default();
        assert!(gate.consume("Abra a calculadora.",false).unwrap().is_empty());
        assert_eq!(gate.consume("Abra a calculadora. Depois escreva",false).unwrap(),vec!["Abra a calculadora."]);
        assert!(gate.consume("Abra a calculadora. Depois escreva",false).unwrap().is_empty());
        assert_eq!(gate.consume("Abra a calculadora. Depois escreva cinco.",true).unwrap(),vec!["Depois escreva cinco."]);
    }
    #[test] fn corrected_prefix_does_not_repeat_actions() {
        let mut gate=VoiceGate::default();
        gate.consume("Abra a calculadora. Depois",false).unwrap();
        assert!(gate.consume("Feche a calculadora. Depois",true).is_err());
        assert_eq!(gate.consume("Próximo pedido.",true).unwrap(),vec!["Próximo pedido."]);
    }
    #[test] fn decimal_number_is_not_a_sentence_boundary() {
        let mut gate=VoiceGate::default();
        assert!(gate.consume("Digite 12.5 por favor",false).unwrap().is_empty());
    }
}
