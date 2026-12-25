//! `/pow+ .. /crt+ <n>` (strings 0xD39D94..0xD39DBC) and `/str+ .. /luk+ <n>`: one parser region of kro_c1.exe
//! (0x857AA7..0x857D5E). The command needs an argument token (0x86A890 > 1); the amount is `atoi` of it. A trait command
//! sends ONE 0x0B24 (mode message 0x13A, type 219 ~ 224) with that amount, a primary one the 0x00BB request (message 0x1E).

use ragnarok_packets::StatUpType;

use crate::Client;

/// The stat-up request of the chat command `command`, None when it is not one.
fn stat_up_command(command: &str, amount: u8) -> Option<StatUpType> {
    Some(match command {
        "/str+" => StatUpType::Strength { amount },
        "/agi+" => StatUpType::Agility { amount },
        "/vit+" => StatUpType::Vitality { amount },
        "/int+" => StatUpType::Intelligence { amount },
        "/dex+" => StatUpType::Dexterity { amount },
        "/luk+" => StatUpType::Luck { amount },
        "/pow+" => StatUpType::Power { amount },
        "/sta+" => StatUpType::Stamina { amount },
        "/wis+" => StatUpType::Wisdom { amount },
        "/spl+" => StatUpType::Spell { amount },
        "/con+" => StatUpType::Concentration { amount },
        "/crt+" => StatUpType::Creativity { amount },
        _ => return None,
    })
}

/// C `atoi`: optional sign, then the leading digits (0 when there are none).
fn atoi(argument: &str) -> i64 {
    let (negative, digits) = match argument.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, argument.strip_prefix('+').unwrap_or(argument)),
    };
    let value = digits.chars().map_while(|character| character.to_digit(10)).fold(0i64, |sum, digit| (sum * 10 + i64::from(digit)).min(1 << 40));
    if negative { -value } else { value }
}

impl Client {
    /// Returns true when the line was one of the stat-up commands.
    pub(crate) fn traits_chat_command(&mut self, text: &str) -> bool {
        let mut words = text.split_whitespace();
        let (Some(command), Some(argument)) = (words.next(), words.next()) else { return false };
        // ponytail: the amount is a byte (0x00BB has one, rAthena never needs more); an amount outside 1..=255 sends nothing.
        let Some(stat_type) = u8::try_from(atoi(argument)).ok().filter(|amount| *amount > 0).and_then(|amount| stat_up_command(command, amount)) else {
            return stat_up_command(command, 1).is_some();
        };
        let _ = self.networking_system.request_stat_up(stat_type);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_twelve_commands_map_to_their_stat() {
        assert_eq!(stat_up_command("/pow+", 3), Some(StatUpType::Power { amount: 3 }));
        assert_eq!(stat_up_command("/crt+", 1), Some(StatUpType::Creativity { amount: 1 }));
        assert_eq!(stat_up_command("/luk+", 9), Some(StatUpType::Luck { amount: 9 }));
        assert_eq!(stat_up_command("/pow", 1), None);
    }

    #[test]
    fn atoi_reads_the_leading_digits() {
        assert_eq!(atoi("5"), 5);
        assert_eq!(atoi("12abc"), 12);
        assert_eq!(atoi("abc"), 0);
        assert_eq!(atoi("-4"), -4);
        assert_eq!(atoi("+7"), 7);
    }
}
