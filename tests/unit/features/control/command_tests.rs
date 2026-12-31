use orb_protocol::PanelName;

use crate::features::conversation::WhichConversation;
use crate::storage::{FactId, MemoryId, SessionId};

use super::{
    CODE_USAGE, COMMANDS, Command, MemoryCommand, REMEMBER_USAGE, after_the_name, from_the_name,
    help_text, parse,
};
use crate::features::control::timer::TimerAnswer;

const FACT_USAGE: &str =
    "Use /memory forget followed by a fact number from /memory facts. (Memories use /forget <id>.)";
const UNKNOWN: &str = "Unknown command. Type /help for commands.";

fn remember(fact: &str) -> Command {
    Command::Remember(fact.to_owned())
}

fn memory(command: MemoryCommand) -> Command {
    Command::Memory(command)
}

fn answer(answer: TimerAnswer, text: &str) -> Command {
    Command::TimerAnswer {
        answer,
        text: text.to_owned(),
    }
}

#[rustfmt::skip]
#[test]
fn parses_each_command_and_its_nearest_non_command() {
    let cases: Vec<(&str, Command)> = vec![
        ("/exit", Command::Exit),
        ("/stop", Command::Stop),
        (" /listen ", Command::Listen),
        ("/listen now", Command::Usage(UNKNOWN)),
        ("  /reset  ", Command::Reset),
        ("close it", Command::Close),
        ("Close it.", Command::Close),
        ("hide that", Command::Close),
        ("  HIDE THAT  ", Command::Close),
        ("close", Command::Prompt("close".into())),
        ("close the stats", Command::Prompt("close the stats".into())),
        ("don't close it yet", Command::Prompt("don't close it yet".into())),
        ("close it now", Command::Prompt("close it now".into())),
        ("hide", Command::Prompt("hide".into())),
        ("yes", answer(TimerAnswer::Yes, "yes")),
        ("Yes.", answer(TimerAnswer::Yes, "Yes.")),
        ("  Yes please!  ", answer(TimerAnswer::Yes, "Yes please!")),
        ("Yeah", answer(TimerAnswer::Yes, "Yeah")),
        ("set it", answer(TimerAnswer::Yes, "set it")),
        ("no", answer(TimerAnswer::No, "no")),
        ("No, thanks.", answer(TimerAnswer::No, "No, thanks.")),
        ("Nope", answer(TimerAnswer::No, "Nope")),
        ("don't", answer(TimerAnswer::No, "don't")),
        ("yes I think the sky is blue", Command::Prompt("yes I think the sky is blue".into())),
        ("no way that is true", Command::Prompt("no way that is true".into())),
        ("yes yes", Command::Prompt("yes yes".into())),
        ("bring up the stats", Command::Show(PanelName::Stats)),
        ("Bring up the stats.", Command::Show(PanelName::Stats)),
        ("Okay, bring up the stats again please.", Command::Show(PanelName::Stats)),
        ("Please show me the dashboard", Command::Show(PanelName::Stats)),
        ("  OPEN THE STATS!  ", Command::Show(PanelName::Stats)),
        ("bring up the stats now", Command::Prompt("bring up the stats now".into())),
        ("don't bring up the stats", Command::Prompt("don't bring up the stats".into())),
        ("show me the stats for the other pi", Command::Prompt("show me the stats for the other pi".into())),
        ("Bring up the stats. Bring up the stats.", Command::Prompt("Bring up the stats. Bring up the stats.".into())),
        ("show the camera", Command::Show(PanelName::Camera)),
        ("Bring up the camera.", Command::Show(PanelName::Camera)),
        ("Show me the camera", Command::Show(PanelName::Camera)),
        ("Okay, show me the camera again please.", Command::Show(PanelName::Camera)),
        ("Jarvis, bring up the camera!", Command::Show(PanelName::Camera)),
        ("  SHOW THE CAMERA  ", Command::Show(PanelName::Camera)),
        ("show the camera roll", Command::Prompt("show the camera roll".into())),
        ("what does the camera see", Command::Prompt("what does the camera see".into())),
        ("don't show the camera", Command::Prompt("don't show the camera".into())),
        ("bring up the camera now", Command::Prompt("bring up the camera now".into())),
        ("show me the camera settings", Command::Prompt("show me the camera settings".into())),
        ("close the camera", Command::Prompt("close the camera".into())),
        ("show the board", Command::ShowBoard),
        ("Show the board.", Command::ShowBoard),
        ("Okay, bring up the board again please.", Command::ShowBoard),
        ("show the board please", Command::ShowBoard),
        ("show the board now", Command::Prompt("show the board now".into())),
        ("don't show the board", Command::Prompt("don't show the board".into())),
        ("show me the board of directors", Command::Prompt("show me the board of directors".into())),
        ("show the chess board", Command::Prompt("show the chess board".into())),
        ("close the board", Command::Prompt("close the board".into())),
        ("add this to my tasks", Command::Prompt("add this to my tasks".into())),
        ("What's on the board?", Command::ShowBoard),
        ("what\u{2019}s on the board", Command::ShowBoard),
        ("Hey Jarvis, what is on the board?", Command::ShowBoard),
        ("what's on the board game shelf", Command::Prompt("what's on the board game shelf".into())),
        ("what's on the whiteboard", Command::Prompt("what's on the whiteboard".into())),
        ("/activity", Command::ShowActivity),
        (" /activity ", Command::ShowActivity),
        ("/activities", Command::Usage(UNKNOWN)),
        ("show the activity", Command::ShowActivity),
        ("Show me the activity.", Command::ShowActivity),
        ("show your activity", Command::ShowActivity),
        ("Okay, open the activity please.", Command::ShowActivity),
        ("show the activity log", Command::Prompt("show the activity log".into())),
        ("show my activity", Command::ShowActivity),
        ("Jarvis, show activity", Command::ShowActivity),
        ("show me the activity page", Command::ShowActivity),
        ("show my activities", Command::Prompt("show my activities".into())),
        ("don't show the activity", Command::Prompt("don't show the activity".into())),
        ("what activity is there", Command::Prompt("what activity is there".into())),
        ("/help", Command::Help),
        ("/code how are timers handled?", Command::Code("how are timers handled?".into())),
        // Q4 of code-questions: `/code` asks without the routing rules.
        (" /code what happens when the speaker is unplugged? ", Command::Code("what happens when the speaker is unplugged?".into())),
        ("/code", Command::Usage(CODE_USAGE)),
        ("/code   ", Command::Usage(CODE_USAGE)),
        ("/codex", Command::Usage(UNKNOWN)),
        ("/code-model", Command::CodeModel(None)),
        ("/code-model sonnet", Command::CodeModel(Some("sonnet".into()))),
        ("/code-model  sonnet ", Command::CodeModel(Some("sonnet".into()))),
        ("/code-models", Command::Usage(UNKNOWN)),
        ("/report", Command::Report),
        ("  /report  ", Command::Report),
        ("/report x", Command::Usage(UNKNOWN)),
        ("report", Command::Prompt("report".into())),
        ("/memories", memory(MemoryCommand::List(None))),
        ("/memories work project", memory(MemoryCommand::List(Some("work project".into())))),
        ("/memory status", memory(MemoryCommand::Status)),
        ("/memory rebuild", memory(MemoryCommand::Rebuild)),
        ("/memory facts", memory(MemoryCommand::Facts)),
        ("/memory forget 7", memory(MemoryCommand::ForgetFact(FactId(7)))),
        ("  /memory forget   12 ", memory(MemoryCommand::ForgetFact(FactId(12)))),
        // Spoken requests to list the facts, with the usual prefixes and punctuation.
        ("what facts do you have", memory(MemoryCommand::Facts)),
        ("What facts do you have?", memory(MemoryCommand::Facts)),
        ("list my facts", memory(MemoryCommand::Facts)),
        ("List facts.", memory(MemoryCommand::Facts)),
        ("Hey Jarvis, list my facts please.", memory(MemoryCommand::Facts)),
        ("Okay, what have you noted?", memory(MemoryCommand::Facts)),
        ("  please list the facts  ", memory(MemoryCommand::Facts)),
        ("what facts do you know about the moon", Command::Prompt("what facts do you know about the moon".into())),
        ("list my facts about cats", Command::Prompt("list my facts about cats".into())),
        ("what facts do you have about cats", Command::Prompt("what facts do you have about cats".into())),
        ("tell me some facts", Command::Prompt("tell me some facts".into())),
        ("list", Command::Prompt("list".into())),
        ("what have you noted down about me today", Command::Prompt("what have you noted down about me today".into())),
        ("/memory forget", Command::Usage(FACT_USAGE)),
        ("/memory forget cat", Command::Usage(FACT_USAGE)),
        ("/memory forget 1 2", Command::Usage(FACT_USAGE)),
        // Memories keep their own command and ids.
        ("/forget 7", memory(MemoryCommand::Forget(MemoryId(7)))),
        ("/forget cat", Command::Usage("Use /forget followed by a numeric memory ID.")),
        ("/forget", Command::Usage("Use /forget followed by a numeric memory ID.")),
        ("  /forget  ", Command::Usage("Use /forget followed by a numeric memory ID.")),
        // The import path keeps its inner spaces.
        ("/import notes from 2024.md", memory(MemoryCommand::Import("notes from 2024.md".into()))),
        // /recall runs the question as a prompt with a search; without one it shows a hint.
        ("/recall what is my cat called?", Command::Recall("what is my cat called?".into())),
        ("  /recall   last time we met  ", Command::Recall("last time we met".into())),
        ("/recall", Command::Usage("Use /recall followed by what you want to remember.")),
        ("  /recall  ", Command::Usage("Use /recall followed by what you want to remember.")),
        ("/recalled it", Command::Usage(UNKNOWN)),
        // An ordinary line that mentions "recall" is still a prompt (the REPL decides on a search).
        ("do you recall my cat?", Command::Prompt("do you recall my cat?".into())),
        ("recall my cat", Command::Prompt("recall my cat".into())),
        ("what does /recall do", Command::Prompt("what does /recall do".into())),
        // "remember that" and /remember save the rest as said, whatever the case or punctuation.
        ("remember that my cat is Miso", remember("my cat is Miso")),
        ("Remember that my cat is Miso.", remember("my cat is Miso.")),
        ("REMEMBER THAT My Cat Is Miso", remember("My Cat Is Miso")),
        ("  remember that   my cat is Miso  ", remember("my cat is Miso")),
        ("Remember that, my cat is Miso", remember("my cat is Miso")),
        ("remember that: my cat is Miso", remember("my cat is Miso")),
        ("Please remember that my cat is Miso", remember("my cat is Miso")),
        ("Hey Jarvis, remember that my cat is Miso.", remember("my cat is Miso.")),
        ("hey jarvis remember that my cat is Miso", remember("my cat is Miso")),
        ("Okay, Jarvis, please remember that my cat is Miso", remember("my cat is Miso")),
        ("remember that timeout is 5 seconds", remember("timeout is 5 seconds")),
        ("remember that one of my cats is Miso", Command::Prompt("remember that one of my cats is Miso".into())),
        ("/remember my cat is Miso", remember("my cat is Miso")),
        ("  /remember   my cat is Miso  ", remember("my cat is Miso")),
        ("/remember", Command::Usage(REMEMBER_USAGE)),
        ("  /remember  ", Command::Usage(REMEMBER_USAGE)),
        ("remember that", Command::Usage(REMEMBER_USAGE)),
        ("Remember that.", Command::Usage(REMEMBER_USAGE)),
        ("Hey Jarvis, remember that", Command::Usage(REMEMBER_USAGE)),
        ("/remembers it", Command::Usage(UNKNOWN)),
        // Near-misses stay prompts: a question about the past, a different word, a mid-line phrase.
        ("remember when we met", Command::Prompt("remember when we met".into())),
        ("remember that time we met", Command::Prompt("remember that time we met".into())),
        ("Remember that day?", Command::Prompt("Remember that day?".into())),
        ("remember that night, it was cold", Command::Prompt("remember that night, it was cold".into())),
        ("Hey Jarvis, remember that one time", Command::Prompt("Hey Jarvis, remember that one time".into())),
        ("remember that one", Command::Prompt("remember that one".into())),
        ("remembering my cat", Command::Prompt("remembering my cat".into())),
        ("remember thatcher is a name", Command::Prompt("remember thatcher is a name".into())),
        ("remember that's odd", Command::Prompt("remember that's odd".into())),
        ("remember my cat is Miso", Command::Prompt("remember my cat is Miso".into())),
        ("do you remember that my cat is Miso", Command::Prompt("do you remember that my cat is Miso".into())),
        ("I remember that my cat is Miso", Command::Prompt("I remember that my cat is Miso".into())),
        ("okayremember that my cat is Miso", Command::Prompt("okayremember that my cat is Miso".into())),
        // /forget takes exactly a numeric id.
        ("/forget 42", memory(MemoryCommand::Forget(MemoryId(42)))),
        ("/forget 4x2", Command::Usage("Use /forget followed by a numeric memory ID.")),
        // "forget that" plus only punctuation or "please" targets the focus...
        ("Forget that", memory(MemoryCommand::ForgetFocus)),
        ("forget that, please.", memory(MemoryCommand::ForgetFocus)),
        // ...anything more is a detail to search for.
        ("forget that file from yesterday", memory(MemoryCommand::ForgetDetail("that file from yesterday".into()))),
        ("forget my preferred editor", memory(MemoryCommand::ForgetDetail("my preferred editor".into()))),
        // As transcribed on the Pi on 2026-11-21, trailing "you" included.
        ("Can you forget that my sister's name is Mia? you", memory(MemoryCommand::ForgetDetail("that my sister's name is Mia? you".into()))),
        ("Jarvis, could you please forget that?", memory(MemoryCommand::ForgetFocus)),
        ("would you forget my editor", memory(MemoryCommand::ForgetDetail("my editor".into()))),
        ("can you forgetting", Command::Prompt("can you forgetting".into())),
        ("can you tell me what to forget", Command::Prompt("can you tell me what to forget".into())),
        // Only a leading "forget" is a command.
        ("I forget that the model is local", Command::Prompt("I forget that the model is local".into())),
        // A mistyped command is never sent to the model; a path or a lone slash still is.
        ("/exits", Command::Usage(UNKNOWN)),
        ("/iste", Command::Usage(UNKNOWN)),
        ("  /speak  ", Command::Usage(UNKNOWN)),
        ("/memory-x", Command::Usage(UNKNOWN)),
        ("/etc/hosts is a file", Command::Prompt("/etc/hosts is a file".into())),
        ("/", Command::Prompt("/".into())),
        ("/ 2 plus 2", Command::Prompt("/ 2 plus 2".into())),
        ("//comment", Command::Prompt("//comment".into())),
        ("what does /listen do", Command::Prompt("what does /listen do".into())),
    ];
    for (input, expected) in cases {
        assert_eq!(parse(input.to_owned()), expected, "{input}");
    }
}

#[test]
fn help_lists_remember() {
    assert!(help_text().contains("/remember <fact>"));
}

#[test]
fn only_the_whole_question_asks_what_is_on_the_screen() {
    for line in [
        "What's on the screen?",
        "What\u{2019}s on your screen right now, Jarvis?",
        "okay, what is on the screen now",
        "What are you showing me?",
        "What am I looking at?",
    ] {
        assert_eq!(parse(line.to_owned()), Command::WhatIsShown, "{line}");
    }
    for line in [
        "What's on the screen of my phone?",
        "What's on tonight?",
        "Put the stats on the screen",
        "Is the shopping list on the screen?",
        "What am I looking at tomorrow?",
    ] {
        assert_eq!(
            parse(line.to_owned()),
            Command::Prompt(line.into()),
            "{line}"
        );
    }
}

#[test]
fn only_the_whole_question_asks_what_jarvis_can_do() {
    let asked = [
        "what can you do",
        "What can you do?",
        "what can you do, Jarvis",
        "Hey Jarvis. What can you do?",
        "Okay, so what can you do for me, please?",
        "Jarvis, what are you able to do?",
        "what can I ask you",
        "What can you help me with?",
        "what can you help with",
        "  WHAT CAN YOU DO AGAIN?  ",
    ];
    for line in asked {
        assert_eq!(parse(line.to_owned()), Command::Abilities, "{line}");
    }

    let for_the_model = [
        "What can you do about the noise?",
        "What can you do with eggs?",
        "Can you do it?",
        "What can I do today?",
        "What did you do?",
        "What can you do today?",
        "Tell me what you can do",
        "What can you do? What can you do?",
        "What can I ask you about France?",
        "What can you help me with in the kitchen?",
        "hey Jarvis",
    ];
    for line in for_the_model {
        assert_eq!(
            parse(line.to_owned()),
            Command::Prompt(line.into()),
            "{line}"
        );
    }
}

#[test]
fn help_lists_every_command_once() {
    let help = help_text();
    assert!(help.starts_with("Commands:"));
    for (usage, _) in COMMANDS {
        assert_eq!(help.matches(usage).count(), 1, "{usage}");
    }
}

#[test]
fn help_lists_report() {
    assert!(help_text().contains("/report"));
}

#[test]
fn help_lists_the_fact_commands() {
    let help = help_text();
    assert!(help.contains("/memory facts"));
    assert!(help.contains("/memory forget <number>"));
}

/// Every verb with every name for it (work-board 01).
#[test]
fn every_way_of_asking_for_the_board_shows_it() {
    for verb in ["show", "show me", "bring up", "open"] {
        for name in ["the board", "the work board", "the tickets", "my tasks"] {
            let line = format!("{verb} {name}");
            assert_eq!(parse(line.clone()), Command::ShowBoard, "{line}");
        }
    }
}

#[test]
fn only_the_whole_question_asks_whether_jarvis_is_online() {
    for line in [
        "are you online",
        "Are you online?",
        "Hey Jarvis, are you online?",
        "okay so are you online right now",
        "Are you online now, Jarvis?",
        "Are you connected to the internet?",
        "Are you connected to internet?",
        "Are you on the internet?",
        "Do you have internet?",
        "Do you have internet access?",
        "Do you have an internet connection?",
        "Is there internet?",
        "Is the internet working?",
    ] {
        assert_eq!(parse(line.to_owned()), Command::Online, "{line}");
    }
    // Another subject, or a question that "yes, it works" would answer wrongly.
    for line in [
        "Is Darren online?",
        "Is the printer online?",
        "Are you online shopping?",
        "Are you offline?",
        "Is the internet down?",
        "Is the printer connected to the internet?",
        "Do you have internet banking?",
        "Why are you online?",
    ] {
        assert_eq!(
            parse(line.to_owned()),
            Command::Prompt(line.to_owned()),
            "{line}"
        );
    }
}

#[test]
fn a_call_that_is_only_the_name_says_nothing_else() {
    let only_the_name = [
        "Hey Jarvis.",
        "Hey, Jarvis!",
        "hey jarvis",
        "  Hey Jarvis?  ",
        "Jarvis",
        "Jarvis.",
        "Hey Jarvis, hey Jarvis.",
        "Hey Jarvis... Jarvis?",
        "Hey Jarvis…",
        "Hey Jervis.",
    ];
    for transcript in only_the_name {
        assert_eq!(after_the_name(transcript), None, "{transcript:?}");
    }
}

#[test]
fn the_name_in_front_of_a_call_is_taken_off_and_nothing_else_is() {
    let cases = [
        ("Hey Jarvis, what's the time?", "what's the time?"),
        ("Hey Jarvis what's the time?", "what's the time?"),
        ("Hey, Jarvis. What's the time?", "What's the time?"),
        ("Jarvis, close it.", "close it."),
        ("Hey Jarvis, hey Jarvis, yes.", "yes."),
        ("Hey Jervis, show the stats.", "show the stats."),
        // Said about him, not to him.
        ("Jarvis is slow today.", "Jarvis is slow today."),
        ("Jarvis's voice is loud.", "Jarvis's voice is loud."),
        // Not a name that speech-to-text has been seen to give him.
        ("Hey Travis, are you coming?", "Hey Travis, are you coming?"),
        ("Hey Travis.", "Hey Travis."),
        ("Hey there.", "Hey there."),
        ("What's the time, Jarvis?", "What's the time, Jarvis?"),
    ];
    for (transcript, rest) in cases {
        assert_eq!(after_the_name(transcript), Some(rest), "{transcript:?}");
    }
}

/// What a tap hears and what a call hears must be the same command.
#[test]
fn a_command_said_in_one_breath_with_the_name_is_the_same_command() {
    for said in ["close it.", "show the stats.", "yes.", "what can you do?"] {
        let called = format!("Hey Jarvis, {said}");
        let rest = after_the_name(&called).expect("something follows the name");
        assert_eq!(parse(rest.to_owned()), parse(said.to_owned()), "{said}");
    }
}

#[test]
fn a_call_is_read_from_the_name_on_and_without_one_it_is_none() {
    let cases = [
        (
            "Fine. Hey, Jarvis, close it.",
            Some("Hey, Jarvis, close it."),
        ),
        ("Café… hey Jervis!", Some("hey Jervis!")),
        (
            " Hey Jarvis, say hey Jarvis.",
            Some("Hey Jarvis, say hey Jarvis."),
        ),
        ("Jarvis, close it.", Some("Jarvis, close it.")),
        ("Hey Travis, are you coming?", None),
        ("They Jarvis it.", None),
        ("Hey there, Jarvis is slow.", None),
        ("Jarvis is slow today.", None),
        ("", None),
    ];
    for (transcript, called) in cases {
        assert_eq!(from_the_name(transcript), called, "{transcript:?}");
    }
}

/// The first five are what the real server wrote for calls (2026-12-30).
#[test]
fn the_name_is_known_as_speech_to_text_spells_it() {
    for name in ["Jarvis", "Javis", "Jivas", "Jovis", "Jabez", "Jervis"] {
        let said = format!("Hey, {name}, what's the time?");
        assert_eq!(after_the_name(&said), Some("what's the time?"), "{name}");
    }
    for other in [
        "Travis", "James", "Jars", "Java", "Jarviss", "Janis", "Jarvis's",
    ] {
        let said = format!("Hey {other}, what's the time?");
        assert_eq!(from_the_name(&said), None, "{other}");
    }
}

#[test]
fn the_fixed_requests_switch_listening_for_the_name_with_the_usual_polite_words() {
    use crate::storage::WakeWordSwitch::{Off, On};

    let switches = [
        ("/name on", On),
        ("/name off", Off),
        ("stop listening for your name", Off),
        ("Stop listening for your name.", Off),
        ("don't listen for your name", Off),
        ("Don’t listen for your name, please.", Off),
        ("do not listen for your name", Off),
        ("Jarvis, stop listening for your name now.", Off),
        (
            "Hey, Jarvis, please stop listening for your name, Jarvis.",
            Off,
        ),
        ("Can you stop listening for your name?", Off),
        ("Could you please stop listening for your name?", Off),
        ("listen for your name", On),
        ("Start listening for your name!", On),
        ("Okay, would you listen for your name again please?", On),
    ];
    for (line, switch) in switches {
        assert_eq!(
            parse(line.to_owned()),
            Command::ListenForName(switch),
            "{line}"
        );
    }

    let ordinary = [
        "stop listening",
        "Stop listening to me.",
        "don't listen",
        "listen for my name",
        "I told him to stop listening for your name",
        "stop listening for your name when the TV is on",
        "why did you stop listening for your name?",
        "do you listen for your name?",
        "when I say so, listen for your name",
    ];
    for line in ordinary {
        assert_eq!(
            parse(line.to_owned()),
            Command::Prompt(line.to_owned()),
            "{line}"
        );
    }

    for line in ["/name", "/name maybe", "/name on please"] {
        assert_eq!(
            parse(line.to_owned()),
            Command::Usage("Use /name on or /name off."),
            "{line}"
        );
    }
}

/// Memory-quality 11: known without the model.
#[test]
fn asking_what_jarvis_remembers_of_him_opens_the_memory_page() {
    for line in [
        "what do you remember about me",
        "What do you remember?",
        "can you show me your memory",
        "show me the memory page please",
        "What do you remember about me?",
        "what do you know about me",
        "show me what you remember",
        "what facts do you remember",
        "what are some facts that you remember",
        "What are some facts that you remember?",
        "Hey Jarvis, what do you remember about me?",
        "Jarvis, can you show me what you remember, please?",
        "so what do you know about me now",
    ] {
        assert_eq!(
            parse(line.to_owned()),
            Command::Memory(MemoryCommand::Facts),
            "{line}"
        );
    }
}

/// A question that only sounds like one of them is left to the model.
#[test]
fn a_question_about_something_in_particular_goes_to_the_model() {
    for line in [
        "what do you remember about the trip",
        "what do you remember saying",
        "show me your memory usage",
        "what do you remember about me and Mia",
        "what do you know about Penang",
        "show me what you remember about the trip",
        "what facts do you remember about cats",
        "do you remember me",
        "what should I remember about me",
    ] {
        assert_eq!(
            parse(line.to_owned()),
            Command::Prompt(line.to_owned()),
            "{line}"
        );
    }
}

#[test]
fn only_the_whole_question_asks_about_the_backup() {
    for line in [
        "/backup",
        "When was the last backup?",
        "when was the last backup",
        "Hey Jarvis, when was the last backup?",
        "Is my backup okay?",
        "is my backup OK",
        "Are my backups working?",
        "Show me the backup.",
        "Can you show me the backup, please?",
        // As speech-to-text may write it.
        "When was the last back up?",
        "Are my back-ups working?",
    ] {
        assert_eq!(parse(line.to_owned()), Command::Backup, "{line}");
    }
    for line in [
        "When was the last backup of my phone?",
        "When is the next backup?",
        "When was the last one?",
        "Is my backup plan okay?",
        "Is my backup okay to delete?",
        "Are my backups working on the laptop?",
        "Show me the backup camera.",
        "Show me how to back up.",
        "Back up my files.",
        "Is Darren my backup?",
    ] {
        assert_eq!(
            parse(line.to_owned()),
            Command::Prompt(line.to_owned()),
            "{line}"
        );
    }
}

#[test]
fn help_lists_the_backup_command() {
    assert!(help_text().contains("/backup"));
}

/// Observability 03: the ways of asking that came after the ticket.
#[test]
fn the_backup_can_be_asked_about_in_more_than_one_way() {
    for line in [
        "When was my last backup?",
        "is the backup working",
        "did the back up work?",
        "can you show me my backups please",
        // As speech-to-text wrote "When was the last backup?" on the Pi.
        "That was the last backup.",
        "I see when was the last backup.",
        "tell me about the latest back-up",
    ] {
        assert_eq!(parse(line.to_owned()), Command::Backup, "{line}");
    }
    for line in [
        "back up my photos",
        "when was my last backup plan",
        "I need a backup",
        "tell me a long story about a sailor who lost his very last backup",
    ] {
        assert_eq!(
            parse(line.to_owned()),
            Command::Prompt(line.to_owned()),
            "{line}"
        );
    }
}

#[test]
fn a_fact_about_a_backup_is_still_saved_or_forgotten() {
    assert_eq!(
        parse("remember that Sunday was the last backup".to_owned()),
        Command::Remember("Sunday was the last backup".to_owned())
    );
    assert_eq!(
        parse("forget that I have a last backup".to_owned()),
        Command::Memory(MemoryCommand::ForgetDetail(
            "that I have a last backup".to_owned()
        ))
    );
}

/// Sessions 01.
#[test]
fn only_a_whole_sentence_starts_a_new_conversation() {
    for line in [
        "new conversation",
        "New conversation.",
        "  New conversation!  ",
        "Jarvis, new conversation.",
        "Hey Jarvis, new conversation.",
        "Hey Javis. New conversation.",
        "New conversation, Jarvis.",
        "New conversation, please.",
        "A new conversation.",
        "Start a new conversation.",
        "Start new conversation",
        "Okay, Jarvis, start a new conversation, please.",
        "Can you start a new conversation?",
        "Let's start a new conversation.",
        "Start over.",
        "start over again",
        "Jarvis, start over.",
        "Let's start over.",
        "Lets start over.",
        "Lets start a new conversation.",
        "Let\u{2019}s start over.",
        "Hey Jarvis, let's start over, please.",
    ] {
        assert_eq!(parse(line.to_owned()), Command::Reset, "{line}");
    }
    for line in [
        "I want to start over with my diet",
        "Start over with my diet.",
        "Don't start over.",
        "Should I start over?",
        "When did we start over?",
        "How do I start a new conversation with my boss?",
        "Start a new conversation with Mara",
        "That was a new conversation.",
        "What is a new conversation?",
        "conversation",
        "start",
        "Hey Jarvis",
    ] {
        assert_eq!(
            parse(line.to_owned()),
            Command::Prompt(line.to_owned()),
            "{line}"
        );
    }
}

/// Sessions 03.
#[test]
fn only_a_whole_sentence_goes_back_to_the_last_conversation() {
    let last = Command::Continue(WhichConversation::Last);
    for line in [
        "/continue",
        "go back to our last conversation",
        "Continue our last conversation.",
        "Go back to the last conversation!",
        "Jarvis, go back to our last conversation.",
        "Hey Jarvis, continue our last conversation, please.",
        "Can you go back to our last conversation?",
        "Let's go back to our last conversation.",
        "Lets continue our previous conversation.",
        "Resume the last conversation.",
        "Return to my last conversation",
        "Carry on with our last chat.",
        "Go back to my last chat.",
        "Continue my previous conversation.",
        "Continue the previous chat.",
        "Continue the previous conversation again.",
    ] {
        assert_eq!(parse(line.to_owned()), last, "{line}");
    }
    for line in [
        "Go back to the last conversation about Korea",
        "Continue our last conversation about the trip.",
        "What was our last conversation about?",
        "Don't go back to our last conversation.",
        "Should we continue our last conversation?",
        "continue",
        "go back",
        "our last conversation",
        "Continue the conversation",
        "Continued our last conversation",
    ] {
        assert_eq!(
            parse(line.to_owned()),
            Command::Prompt(line.to_owned()),
            "{line}"
        );
    }
}

#[test]
fn a_conversation_is_chosen_by_its_number() {
    assert_eq!(
        parse("/continue 12".to_owned()),
        Command::Continue(WhichConversation::Chosen(SessionId(12)))
    );
    for line in ["/continue twelve", "/continue 1 2"] {
        assert!(
            matches!(parse(line.to_owned()), Command::Usage(_)),
            "{line}"
        );
    }
}

/// Speaks-first 08.
#[test]
fn only_the_summary_of_the_day_is_asked_for() {
    for line in [
        "/summary",
        "Give me my summary",
        "Hey Jarvis, give me my summary.",
        "Could you give me the summary, please?",
        "What's my summary?",
        "What is the summary for today?",
        "Show me my daily summary again",
        "My summary, please.",
        "Give me a summary of my day.",
        "Summarize my day",
    ] {
        assert_eq!(parse(line.to_owned()), Command::Summary, "{line}");
    }
    for line in [
        "Give me a summary",
        "Give me a summary of the book",
        "Give me the summary of today's news",
        "Summarize that",
        "Write my summary for school",
        "What was in my summary?",
    ] {
        assert_eq!(
            parse(line.to_owned()),
            Command::Prompt(line.to_owned()),
            "{line}"
        );
    }
    assert!(help_text().contains("/summary"));
}

#[test]
fn the_past_conversations_are_asked_for_without_the_model() {
    for line in [
        "/conversations",
        "show my conversations",
        "Show me my past conversations.",
        "Show my chats",
        "Open my old chats, please.",
        "Hey Jarvis, show me our conversations",
        "Jarvis, can you show my conversations please?",
    ] {
        assert_eq!(parse(line.to_owned()), Command::ShowConversations, "{line}");
    }
    for line in [
        "show my conversations with Anna about Korea",
        "why did you show my conversations",
        "show me the conversation we had yesterday",
        "I had two conversations today",
        "my conversations",
    ] {
        assert_eq!(
            parse(line.to_owned()),
            Command::Prompt(line.to_owned()),
            "{line}"
        );
    }
    assert!(help_text().contains("/conversations"));
}

#[test]
fn deleting_every_conversation_is_asked_for_in_fixed_sentences() {
    for line in [
        // The sentences of the ticket's table.
        "Delete all our conversations",
        "delete all my conversations",
        "delete all conversations",
        "clear all my chats",
        "delete my chat history",
        "Delete all our conversations.",
        "Hey Jarvis, delete all conversations, please",
        "Javis, can you delete all of my conversations?",
        "Okay, could you please clear our chat history now?",
        "erase all my convos",
        "remove all the chats",
    ] {
        assert_eq!(
            parse(line.to_owned()),
            Command::DeleteAllConversations,
            "{line}"
        );
    }
    // Not this command: left to the model.
    for line in [
        "Delete this conversation",
        "delete the conversation about Korea",
        "delete the conversation",
        "How do I delete all my conversations on WhatsApp?",
        "delete all my conversations on WhatsApp",
        "delete all my conversations with Anna",
        "delete all conversations about Korea",
        "don't delete all my conversations",
        "did you delete all my conversations?",
        "delete all my facts",
        "clear all my timers",
        "delete everything",
        "delete all",
    ] {
        assert_eq!(
            parse(line.to_owned()),
            Command::Prompt(line.to_owned()),
            "{line}"
        );
    }
    // As today.
    assert_eq!(
        parse("Forget everything".to_owned()),
        Command::Memory(MemoryCommand::ForgetDetail("everything".to_owned()))
    );
    assert!(help_text().contains("delete all our conversations"));
}

#[test]
fn what_jarvis_told_by_himself_is_asked_for_without_the_model() {
    for line in [
        "/alerts",
        "What did I miss?",
        "what have I missed",
        "Did I miss anything?",
        "Show me my alerts.",
        "Show the alerts",
        "Hey Jarvis, what did I miss?",
        "Jarvis, can you show me my alerts please?",
    ] {
        assert_eq!(parse(line.to_owned()), Command::ShowAlerts, "{line}");
    }
    for line in [
        "What did I miss in the meeting?",
        "Did I miss anything about the trip?",
        "show me my alerts from the bank",
        "what is an alert",
    ] {
        assert_eq!(
            parse(line.to_owned()),
            Command::Prompt(line.to_owned()),
            "{line}"
        );
    }
    assert!(help_text().contains("/alerts"));
}
