use super::{Session, Update};

#[test]
#[ignore = "downloads ~260 MB: AQUILUM_SPEECH_ROOT=<folder> AQUILUM_SPEECH_WAV=<16-bit mono wav>"]
fn installs_the_accurate_tier_and_transcribes_a_recording() {
    let root = std::path::PathBuf::from(std::env::var("AQUILUM_SPEECH_ROOT").unwrap());
    let wav = std::fs::read(std::env::var("AQUILUM_SPEECH_WAV").unwrap()).unwrap();
    let mut last = 0;
    let mut progress = |done: u64, total: u64| {
        if done * 10 / total.max(1) != last {
            last = done * 10 / total.max(1);
            eprintln!("{done} / {total}");
        }
    };
    super::super::install(&root, super::super::Tier::Accurate, false, &mut progress, &Default::default()).unwrap();
    assert_eq!(super::super::installed(&root, false), Some(super::super::Tier::Accurate));
    assert_eq!(super::super::disk_bytes(&root), super::super::Tier::Accurate.installed_bytes(false));
    assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 16_000);
    let samples: Vec<f32> = wav[44..].as_chunks::<2>().0.iter().map(|pair| i16::from_le_bytes(*pair) as f32 / 32768.0).collect();
    let mut session = Session::open(&root, 2, false).unwrap();
    session.set_terms(&["Aquilum".to_owned(), "Dropbox".to_owned(), "Markdown".to_owned(), "\u{43f}\u{440}\u{43e}\u{435}\u{43a}\u{442}\u{44b}".to_owned()]);
    session.start(&[vec![48_000]]).unwrap();
    let tripled: Vec<f32> = samples.iter().flat_map(|&sample| [sample; 3]).collect();
    let updates: Vec<Update> = paced(&mut session, &[&tripled], 4_800).into_iter().map(|(_, update)| update).collect();
    let finals: Vec<&String> = updates.iter().filter_map(|update| if let Update::Final(text) = update { Some(text) } else { None }).collect();
    eprintln!("drafts {}, finals {finals:#?}", updates.len() - finals.len());
    assert!(!finals.is_empty());
}

#[test]
#[ignore = "downloads ~75 MB into the folder of the test above: AQUILUM_SPEECH_ROOT=<folder> AQUILUM_ENGLISH_WAV=<16-bit mono wav>"]
fn english_accurate_tier_transcribes_a_recording() {
    let root = std::path::PathBuf::from(std::env::var("AQUILUM_SPEECH_ROOT").unwrap());
    let wav = std::fs::read(std::env::var("AQUILUM_ENGLISH_WAV").unwrap()).unwrap();
    super::super::install(&root, super::super::Tier::Accurate, true, &mut |_, _| {}, &Default::default()).unwrap();
    assert_eq!(super::super::installed(&root, true), Some(super::super::Tier::Accurate));
    assert_eq!(super::super::installed(&root, false), Some(super::super::Tier::Accurate));
    let samples: Vec<f32> = wav[44..].as_chunks::<2>().0.iter().map(|pair| i16::from_le_bytes(*pair) as f32 / 32768.0).collect();
    let mut session = Session::open(&root, 1, true).unwrap();
    session.start(&[vec![16_000]]).unwrap();
    let text = paced(&mut session, &[&samples], 1_600).into_iter().filter_map(|(_, update)| match update { Update::Final(text) => Some(text), _ => None }).collect::<Vec<_>>().join(" ");
    assert!(text.to_lowercase().contains("portrait") && text.contains(','), "{text}");

    session.start(&[vec![16_000], vec![16_000]]).unwrap();
    let silence = vec![0.0; samples.len()];
    let heard = paced(&mut session, &[&silence, &samples], 1_600);
    assert!(heard.iter().all(|(channel, _)| *channel == 1), "{heard:?}");
    assert!(heard.iter().any(|(_, update)| matches!(update, Update::Final(text) if text.to_lowercase().contains("portrait"))));
}

#[test]
#[ignore = "requires AQUILUM_SPEECH_ROOT with the accurate tier, AQUILUM_SPEECH_WAV (played) and AQUILUM_NEAR_WAV (spoken), 16 kHz"]
fn the_microphone_does_not_repeat_what_the_speakers_play() {
    let read = |name: &str| samples(&std::fs::read(std::env::var(name).unwrap()).unwrap());
    let (played, spoken) = (read("AQUILUM_SPEECH_WAV"), read("AQUILUM_NEAR_WAV"));
    let rate = 16_000;
    let (delay, start) = (rate * 15 / 100, rate * 10);
    let length = played.len().max(start + spoken.len()) + rate * 2;
    let system: Vec<f32> = (0..length).map(|at| played.get(at).copied().unwrap_or(0.0)).collect();
    let microphone: Vec<f32> = (0..length).map(|at| {
        let echo = at.checked_sub(delay).and_then(|at| played.get(at)).map_or(0.0, |sample| 0.3 * sample);
        echo + at.checked_sub(start).and_then(|at| spoken.get(at)).copied().unwrap_or(0.0)
    }).collect();
    let mut session = Session::open(std::path::Path::new(&std::env::var("AQUILUM_SPEECH_ROOT").unwrap()), 2, false).unwrap();
    session.start(&[vec![16_000], vec![16_000]]).unwrap();
    session.process_microphone(0, Some(1));
    let heard = paced(&mut session, &[&microphone, &system], 1_600);
    let text = |wanted: usize| heard.iter().filter_map(|(channel, update)| match update { Update::Final(text) if *channel == wanted => Some(text.as_str()), _ => None }).collect::<Vec<_>>().join(" ");
    let (mine, theirs) = (text(0), text(1));
    eprintln!("microphone: {mine}\nsystem: {theirs}");
    assert!(theirs.contains("Dropbox"), "{theirs}");
    assert!(!mine.contains("Dropbox") && !mine.contains("молоко"), "{mine}");
    assert!(mine.to_lowercase().contains("лукоморья"), "{mine}");
}

#[test]
#[ignore = "plays AQUILUM_SPEECH_WAV in real time through the accurate tier at AQUILUM_SPEECH_ROOT"]
fn drafts_keep_flowing_while_a_phrase_is_finished() {
    use std::time::{Duration, Instant};
    let speech = samples(&std::fs::read(std::env::var("AQUILUM_SPEECH_WAV").unwrap()).unwrap());
    let mut session = Session::open(std::path::Path::new(&std::env::var("AQUILUM_SPEECH_ROOT").unwrap()), 2, false).unwrap();
    session.start(&[vec![16_000]]).unwrap();
    let (start, mut out, mut longest) = (Instant::now(), Vec::new(), Duration::ZERO);
    let mut played = 0;
    while played < speech.len() {
        std::thread::sleep(Duration::from_millis(50));
        let due = ((start.elapsed().as_secs_f64() * 16_000.0) as usize).min(speech.len());
        session.push(0, 0, &speech[played..due]);
        played = due;
        let pulled = Instant::now();
        session.pull(start.elapsed(), &mut out);
        longest = longest.max(pulled.elapsed());
        out.clear();
    }
    session.finish(&mut out);
    assert!(longest < Duration::from_millis(100));
}

fn paced(session: &mut Session, channels: &[&[f32]], step: usize) -> Vec<(usize, Update)> {
    let mut out = Vec::new();
    let longest = channels.iter().map(|samples| samples.len()).max().unwrap_or(0);
    for (index, at) in (0..longest).step_by(step).enumerate() {
        for (channel, samples) in channels.iter().enumerate() {
            session.push(channel, 0, &samples[at.min(samples.len())..(at + step).min(samples.len())]);
        }
        session.pull(std::time::Duration::from_millis(index as u64 * 100 + 220), &mut out);
    }
    session.finish(&mut out);
    out
}

fn samples(wav: &[u8]) -> Vec<f32> {
    let data = wav.windows(4).position(|tag| tag == b"data").unwrap() + 8;
    wav[data..].as_chunks::<2>().0.iter().map(|pair| i16::from_le_bytes(*pair) as f32 / 32768.0).collect()
}
