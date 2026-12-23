//! What a wish that the client gave back is for. The client takes pairing, acts and forgetting and
//! hands back the rest, which only the platform can do: scan the Wi-Fi, join a network, set the
//! backlight. Forgetting a home leaves the Wi-Fi alone: the words on the screen, Disconnect and
//! "Esc to forget it", name the home and never the network.

use crate::secret::Secret;
use open_cardputer_face::Wish;

/// What the platform does.
#[derive(Debug, PartialEq, Eq)]
pub enum Platform {
    Scan,
    Join {
        ssid: String,
        password: Secret,
    },
    Brightness(u8),
    /// A wish that the client keeps and that came back: nothing is done with it.
    Nothing,
}

/// The work of the platform in a wish.
pub fn platform(wish: Wish) -> Platform {
    match wish {
        Wish::Scan => Platform::Scan,
        Wish::Join { ssid, password } => Platform::Join {
            ssid,
            password: Secret::new(password),
        },
        Wish::Brightness(percent) => Platform::Brightness(percent),
        Wish::Pair { .. } | Wish::Act(_) | Wish::Forget => Platform::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_join_and_brightness_are_for_the_platform() {
        assert_eq!(platform(Wish::Scan), Platform::Scan);
        assert_eq!(platform(Wish::Brightness(40)), Platform::Brightness(40));
        let joined = platform(Wish::Join {
            ssid: "Attic".into(),
            password: "hunter2".into(),
        });
        match joined {
            Platform::Join { ssid, password } => {
                assert_eq!(ssid, "Attic");
                assert_eq!(password.expose(), "hunter2");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn what_the_client_keeps_is_never_a_job_of_the_platform_and_forgetting_leaves_the_wifi() {
        for wish in [Wish::Pair { home: "a".into() }, Wish::Forget] {
            assert_eq!(platform(wish), Platform::Nothing);
        }
    }

    #[test]
    fn a_password_does_not_show_in_the_debug_text_of_a_job() {
        let job = platform(Wish::Join {
            ssid: "Attic".into(),
            password: "hunter2".into(),
        });
        assert!(!format!("{job:?}").contains("hunter2"));
    }
}
