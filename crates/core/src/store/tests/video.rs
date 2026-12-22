//! Store tests: video.

use rusqlite::params;

use super::super::*;
use crate::model::{AudioChoice, Engine, Priority, VideoOptions};

use super::{sample, subtitled, tracks};

#[test]
fn video_options_round_trip() {
    let store = Store::open_in_memory().expect("open");
    for (name, video) in [
        (
            "a",
            Some(VideoOptions::Mp4 {
                max_height: Some(720),
                subtitles: None,
                audio: AudioChoice::Default,
            }),
        ),
        (
            "b",
            Some(VideoOptions::Mp4 {
                max_height: None,
                subtitles: None,
                audio: AudioChoice::Default,
            }),
        ),
        ("c", Some(VideoOptions::Mp3 { audio_kbps: 192 })),
        ("d", None),
    ] {
        let mut new = sample(name, Priority::Normal, 1);
        new.engine = Engine::Video;
        new.video = video;
        store.insert(&new).expect("insert");
    }

    let videos: Vec<_> = store
        .list()
        .expect("list")
        .into_iter()
        .map(|d| d.video)
        .collect();
    assert_eq!(
        videos,
        [
            Some(VideoOptions::Mp4 {
                max_height: Some(720),
                subtitles: None,
                audio: AudioChoice::Default,
            }),
            Some(VideoOptions::Mp4 {
                max_height: None,
                subtitles: None,
                audio: AudioChoice::Default,
            }),
            Some(VideoOptions::Mp3 { audio_kbps: 192 }),
            None,
        ]
    );
}

#[test]
fn invalid_stored_video_format_is_reported() {
    let store = Store::open_in_memory().expect("open");
    let id = store
        .insert(&sample("a", Priority::Normal, 1))
        .expect("insert");
    store
        .conn
        .execute(
            "UPDATE downloads SET video_format = 'avi' WHERE id = ?1",
            params![id],
        )
        .expect("corrupt");

    assert!(matches!(
        store.list(),
        Err(StoreError::InvalidValue {
            column: "video_format",
            ..
        })
    ));
}

#[test]
fn the_subtitle_choice_is_kept_with_the_download() {
    let store = Store::open_in_memory().expect("open");
    let choices = [
        tracks(&[("en", false)], false),
        tracks(&[("pt-BR", true), ("en", false), ("fr", true)], true),
        None,
    ];
    for (index, choice) in choices.iter().enumerate() {
        let mut new = sample(&index.to_string(), Priority::Normal, index as i64);
        new.engine = Engine::Video;
        new.video = Some(subtitled(choice.clone()));
        store.insert(&new).expect("insert");
    }

    let kept: Vec<_> = store
        .list()
        .expect("list")
        .into_iter()
        .map(|row| row.video)
        .collect();

    let expected: Vec<_> = choices
        .into_iter()
        .map(|choice| Some(subtitled(choice)))
        .collect();
    assert_eq!(kept, expected);
}

#[test]
fn a_damaged_stored_subtitle_language_is_reported() {
    let store = Store::open_in_memory().expect("open");
    let mut new = sample("a", Priority::Normal, 1);
    new.engine = Engine::Video;
    new.video = Some(subtitled(tracks(&[("en", false)], false)));
    let id = store.insert(&new).expect("insert");
    store
        .conn
        .execute(
            "UPDATE downloads SET video_sub_tracks = 'en,--exec' WHERE id = ?1",
            params![id],
        )
        .expect("corrupt");

    assert!(matches!(
        store.list(),
        Err(StoreError::InvalidValue {
            column: "video_sub_tracks",
            ..
        })
    ));
}

#[test]
fn the_audio_choice_is_kept_with_the_download() {
    let store = Store::open_in_memory().expect("open");
    let choices = [
        AudioChoice::Default,
        AudioChoice::language("hi").expect("hi"),
        AudioChoice::AllTracks(Vec::new()),
        AudioChoice::all_tracks(&["en".to_owned(), "hi".to_owned()]),
    ];
    for (index, audio) in choices.iter().enumerate() {
        let mut new = sample(&index.to_string(), Priority::Normal, index as i64);
        new.engine = Engine::Video;
        new.video = Some(VideoOptions::Mp4 {
            max_height: None,
            subtitles: tracks(&[("en", false)], true),
            audio: audio.clone(),
        });
        store.insert(&new).expect("insert");
    }

    let kept: Vec<AudioChoice> = store
        .list()
        .expect("list")
        .into_iter()
        .filter_map(|row| match row.video {
            Some(VideoOptions::Mp4 { audio, .. }) => Some(audio),
            _ => None,
        })
        .collect();

    assert_eq!(kept, choices);
}

#[test]
fn a_damaged_stored_audio_choice_is_reported() {
    let store = Store::open_in_memory().expect("open");
    let mut new = sample("a", Priority::Normal, 1);
    new.engine = Engine::Video;
    new.video = Some(subtitled(None));
    let id = store.insert(&new).expect("insert");
    store
        .conn
        .execute(
            "UPDATE downloads SET video_audio = 'lang:--exec' WHERE id = ?1",
            params![id],
        )
        .expect("corrupt");

    assert!(matches!(
        store.list(),
        Err(StoreError::InvalidValue {
            column: "video_audio",
            ..
        })
    ));
}

#[test]
fn active_seconds_start_at_zero_and_add_up() {
    let store = Store::open_in_memory().expect("open");
    let id = store
        .insert(&sample("a", Priority::Normal, 1))
        .expect("insert");
    assert_eq!(store.list().expect("list")[0].active_secs, 0);

    store.add_active_secs(id, 5).expect("first run");
    store.add_active_secs(id, 7).expect("second run");

    assert_eq!(store.list().expect("list")[0].active_secs, 12);
    assert!(matches!(
        store.add_active_secs(id + 1, 1),
        Err(StoreError::NotFound(_))
    ));
}

#[test]
fn an_old_all_tracks_value_still_loads_and_a_bad_list_is_reported() {
    let store = Store::open_in_memory().expect("open");
    let mut new = sample("a", Priority::Normal, 1);
    new.engine = Engine::Video;
    new.video = Some(subtitled(None));
    let id = store.insert(&new).expect("insert");
    let set = |text: &str| {
        store
            .conn
            .execute(
                "UPDATE downloads SET video_audio = ?1 WHERE id = ?2",
                params![text, id],
            )
            .expect("set");
    };
    let audio = || match store.list().map(|rows| rows[0].video.clone()) {
        Ok(Some(VideoOptions::Mp4 { audio, .. })) => Ok(audio),
        Ok(_) => panic!("expected MP4"),
        Err(error) => Err(error),
    };

    // The plain `all` of version 9 rows decodes to no languages.
    set("all");
    assert_eq!(audio().expect("old"), AudioChoice::AllTracks(Vec::new()));
    set("all:en,pt-BR");
    assert_eq!(
        audio().expect("list"),
        AudioChoice::all_tracks(&["en".to_owned(), "pt-BR".to_owned()])
    );
    for bad in ["all:", "all:en,--exec"] {
        set(bad);
        assert!(matches!(
            audio(),
            Err(StoreError::InvalidValue {
                column: "video_audio",
                ..
            })
        ));
    }
}
