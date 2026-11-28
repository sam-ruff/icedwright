//! Named keys and physical key codes, mirroring `iced_core::keyboard::key::Named` and
//! `iced_core::keyboard::key::Code` one to one, so this crate compiles without iced.

macro_rules! key_enum {
    (
        $(#[doc = $doc:literal])+
        $name:ident, $iced:ident, $mode:ident,
        [$($variant:ident),+ $(,)?]
    ) => {
        $(#[doc = $doc])+
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
        #[non_exhaustive]
        pub enum $name {
            $(
                #[doc = concat!("`", stringify!($variant), "`.")]
                $variant,
            )+
        }

        impl $name {
            /// Every value, in iced's declaration order.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// The name, as written in a chord.
            #[must_use]
            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => stringify!($variant),)+
                }
            }

            /// The value with this exact name.
            #[must_use]
            pub fn from_name(name: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|key| key.name() == name)
            }
        }

        impl ::core::fmt::Display for $name {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                f.write_str(self.name())
            }
        }

        #[cfg(feature = "iced")]
        impl From<$name> for iced_core::keyboard::key::$iced {
            fn from(key: $name) -> Self {
                type Iced = iced_core::keyboard::key::$iced;
                match key {
                    $($name::$variant => Iced::$variant,)+
                }
            }
        }

        key_enum!(@from_iced $mode, $name, $iced, [$($variant),+]);
    };

    (@from_iced exhaustive, $name:ident, $iced:ident, [$($variant:ident),+]) => {
        #[cfg(feature = "iced")]
        impl From<iced_core::keyboard::key::$iced> for $name {
            fn from(key: iced_core::keyboard::key::$iced) -> Self {
                type Iced = iced_core::keyboard::key::$iced;
                match key {
                    $(Iced::$variant => $name::$variant,)+
                }
            }
        }
    };

    (@from_iced non_exhaustive, $name:ident, $iced:ident, [$($variant:ident),+]) => {
        /// iced's code enum is non-exhaustive, so a code added after 0.14 has no mirror.
        #[cfg(feature = "iced")]
        impl TryFrom<iced_core::keyboard::key::$iced> for $name {
            type Error = UnsupportedKeyCode;

            fn try_from(key: iced_core::keyboard::key::$iced) -> Result<Self, UnsupportedKeyCode> {
                type Iced = iced_core::keyboard::key::$iced;
                match key {
                    $(Iced::$variant => Ok($name::$variant),)+
                    other => Err(UnsupportedKeyCode(format!("{other:?}"))),
                }
            }
        }
    };
}

/// A physical key code from iced that this version of icedwright has no mirror for.
#[cfg(feature = "iced")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsupportedKeyCode(String);

#[cfg(feature = "iced")]
impl ::core::fmt::Display for UnsupportedKeyCode {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        write!(f, "key code `{}` has no icedwright equivalent", self.0)
    }
}

#[cfg(feature = "iced")]
impl std::error::Error for UnsupportedKeyCode {}

key_enum! {
    /// A key with a name rather than a character, such as `Enter` or `F5`.
    NamedKey, Named, exhaustive, [
        Alt, AltGraph, CapsLock, Control, Fn, FnLock, NumLock, ScrollLock, Shift, Symbol,
        SymbolLock, Meta, Hyper, Super, Enter, Tab, Space, ArrowDown, ArrowLeft, ArrowRight,
        ArrowUp, End, Home, PageDown, PageUp, Backspace, Clear, Copy, CrSel, Cut, Delete,
        EraseEof, ExSel, Insert, Paste, Redo, Undo, Accept, Again, Attn, Cancel, ContextMenu,
        Escape, Execute, Find, Help, Pause, Play, Props, Select, ZoomIn, ZoomOut,
        BrightnessDown, BrightnessUp, Eject, LogOff, Power, PowerOff, PrintScreen, Hibernate,
        Standby, WakeUp, AllCandidates, Alphanumeric, CodeInput, Compose, Convert, FinalMode,
        GroupFirst, GroupLast, GroupNext, GroupPrevious, ModeChange, NextCandidate,
        NonConvert, PreviousCandidate, Process, SingleCandidate, HangulMode, HanjaMode,
        JunjaMode, Eisu, Hankaku, Hiragana, HiraganaKatakana, KanaMode, KanjiMode, Katakana,
        Romaji, Zenkaku, ZenkakuHankaku, Soft1, Soft2, Soft3, Soft4, ChannelDown, ChannelUp,
        Close, MailForward, MailReply, MailSend, MediaClose, MediaFastForward, MediaPause,
        MediaPlay, MediaPlayPause, MediaRecord, MediaRewind, MediaStop, MediaTrackNext,
        MediaTrackPrevious, New, Open, Print, Save, SpellCheck, Key11, Key12,
        AudioBalanceLeft, AudioBalanceRight, AudioBassBoostDown, AudioBassBoostToggle,
        AudioBassBoostUp, AudioFaderFront, AudioFaderRear, AudioSurroundModeNext,
        AudioTrebleDown, AudioTrebleUp, AudioVolumeDown, AudioVolumeUp, AudioVolumeMute,
        MicrophoneToggle, MicrophoneVolumeDown, MicrophoneVolumeUp, MicrophoneVolumeMute,
        SpeechCorrectionList, SpeechInputToggle, LaunchApplication1, LaunchApplication2,
        LaunchCalendar, LaunchContacts, LaunchMail, LaunchMediaPlayer, LaunchMusicPlayer,
        LaunchPhone, LaunchScreenSaver, LaunchSpreadsheet, LaunchWebBrowser, LaunchWebCam,
        LaunchWordProcessor, BrowserBack, BrowserFavorites, BrowserForward, BrowserHome,
        BrowserRefresh, BrowserSearch, BrowserStop, AppSwitch, Call, Camera, CameraFocus,
        EndCall, GoBack, GoHome, HeadsetHook, LastNumberRedial, Notification, MannerMode,
        VoiceDial, TV, TV3DMode, TVAntennaCable, TVAudioDescription, TVAudioDescriptionMixDown,
        TVAudioDescriptionMixUp, TVContentsMenu, TVDataService, TVInput, TVInputComponent1,
        TVInputComponent2, TVInputComposite1, TVInputComposite2, TVInputHDMI1, TVInputHDMI2,
        TVInputHDMI3, TVInputHDMI4, TVInputVGA1, TVMediaContext, TVNetwork, TVNumberEntry,
        TVPower, TVRadioService, TVSatellite, TVSatelliteBS, TVSatelliteCS, TVSatelliteToggle,
        TVTerrestrialAnalog, TVTerrestrialDigital, TVTimer, AVRInput, AVRPower, ColorF0Red,
        ColorF1Green, ColorF2Yellow, ColorF3Blue, ColorF4Grey, ColorF5Brown,
        ClosedCaptionToggle, Dimmer, DisplaySwap, DVR, Exit, FavoriteClear0, FavoriteClear1,
        FavoriteClear2, FavoriteClear3, FavoriteRecall0, FavoriteRecall1, FavoriteRecall2,
        FavoriteRecall3, FavoriteStore0, FavoriteStore1, FavoriteStore2, FavoriteStore3, Guide,
        GuideNextDay, GuidePreviousDay, Info, InstantReplay, Link, ListProgram, LiveContent,
        Lock, MediaApps, MediaAudioTrack, MediaLast, MediaSkipBackward, MediaSkipForward,
        MediaStepBackward, MediaStepForward, MediaTopMenu, NavigateIn, NavigateNext,
        NavigateOut, NavigatePrevious, NextFavoriteChannel, NextUserProfile, OnDemand, Pairing,
        PinPDown, PinPMove, PinPToggle, PinPUp, PlaySpeedDown, PlaySpeedReset, PlaySpeedUp,
        RandomToggle, RcLowBattery, RecordSpeedNext, RfBypass, ScanChannelsToggle,
        ScreenModeNext, Settings, SplitScreenToggle, STBInput, STBPower, Subtitle, Teletext,
        VideoModeNext, Wink, ZoomToggle, F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12,
        F13, F14, F15, F16, F17, F18, F19, F20, F21, F22, F23, F24, F25, F26, F27, F28, F29,
        F30, F31, F32, F33, F34, F35,
    ]
}

key_enum! {
    /// A physical key by its position, such as `KeyK` or `Digit1`, whatever the layout.
    KeyCode, Code, non_exhaustive, [
        Backquote, Backslash, BracketLeft, BracketRight, Comma, Digit0, Digit1, Digit2,
        Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9, Equal, IntlBackslash, IntlRo,
        IntlYen, KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM,
        KeyN, KeyO, KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ, Minus,
        Period, Quote, Semicolon, Slash, AltLeft, AltRight, Backspace, CapsLock, ContextMenu,
        ControlLeft, ControlRight, Enter, SuperLeft, SuperRight, ShiftLeft, ShiftRight, Space,
        Tab, Convert, KanaMode, Lang1, Lang2, Lang3, Lang4, Lang5, NonConvert, Delete, End,
        Help, Home, Insert, PageDown, PageUp, ArrowDown, ArrowLeft, ArrowRight, ArrowUp,
        NumLock, Numpad0, Numpad1, Numpad2, Numpad3, Numpad4, Numpad5, Numpad6, Numpad7,
        Numpad8, Numpad9, NumpadAdd, NumpadBackspace, NumpadClear, NumpadClearEntry,
        NumpadComma, NumpadDecimal, NumpadDivide, NumpadEnter, NumpadEqual, NumpadHash,
        NumpadMemoryAdd, NumpadMemoryClear, NumpadMemoryRecall, NumpadMemoryStore,
        NumpadMemorySubtract, NumpadMultiply, NumpadParenLeft, NumpadParenRight, NumpadStar,
        NumpadSubtract, Escape, Fn, FnLock, PrintScreen, ScrollLock, Pause, BrowserBack,
        BrowserFavorites, BrowserForward, BrowserHome, BrowserRefresh, BrowserSearch,
        BrowserStop, Eject, LaunchApp1, LaunchApp2, LaunchMail, MediaPlayPause, MediaSelect,
        MediaStop, MediaTrackNext, MediaTrackPrevious, Power, Sleep, AudioVolumeDown,
        AudioVolumeMute, AudioVolumeUp, WakeUp, Meta, Hyper, Turbo, Abort, Resume, Suspend,
        Again, Copy, Cut, Find, Open, Paste, Props, Select, Undo, Hiragana, Katakana, F1, F2,
        F3, F4, F5, F6, F7, F8, F9, F10, F11, F12, F13, F14, F15, F16, F17, F18, F19, F20, F21,
        F22, F23, F24, F25, F26, F27, F28, F29, F30, F31, F32, F33, F34, F35,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_are_unique() {
        for key in NamedKey::ALL {
            assert_eq!(NamedKey::from_name(key.name()), Some(*key));
            assert_eq!(key.to_string(), key.name());
        }
        for code in KeyCode::ALL {
            assert_eq!(KeyCode::from_name(code.name()), Some(*code));
        }
        assert_eq!(NamedKey::from_name("enter"), None);
        assert_eq!(KeyCode::from_name("K"), None);
    }

    #[test]
    fn tables_have_every_iced_variant() {
        assert_eq!(NamedKey::ALL.len(), 306);
        assert_eq!(KeyCode::ALL.len(), 194);
    }
}
