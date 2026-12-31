use crate::models::{TagUpdate, Track};
use lofty::config::WriteOptions;
use lofty::file::{TaggedFileExt, AudioFile};
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey, Tag};
use std::path::Path;

pub fn write_track_tags(track: &Track, update: &TagUpdate) -> Result<Track, String> {
    let path = Path::new(&track.path);
    let mut tagged_file = Probe::open(path)
        .map_err(|e| format!("Failed to open file: {e}"))?
        .read()
        .map_err(|e| format!("Failed to read tags: {e}"))?;

    let tag = match tagged_file.primary_tag_mut() {
        Some(t) => t,
        None => {
            if let Some(first) = tagged_file.first_tag_mut() {
                first
            } else {
                let tag_type = tagged_file.primary_tag_type();
                tagged_file.insert_tag(Tag::new(tag_type));
                tagged_file
                    .primary_tag_mut()
                    .ok_or_else(|| "Could not create metadata tag".to_string())?
            }
        }
    };

    tag.set_title(update.title.clone());
    tag.set_artist(update.artist.clone());
    tag.set_album(update.album.clone());
    if !update.album_artist.trim().is_empty() {
        tag.insert_text(ItemKey::AlbumArtist, update.album_artist.clone());
    } else {
        tag.remove_key(&ItemKey::AlbumArtist);
    }
    if !update.genre.trim().is_empty() {
        tag.set_genre(update.genre.clone());
    } else {
        tag.remove_key(&ItemKey::Genre);
    }
    if let Some(y) = update.year {
        if y > 0 {
            tag.set_year(y as u32);
        } else {
            tag.remove_key(&ItemKey::Year);
        }
    } else {
        tag.remove_key(&ItemKey::Year);
    }
    if let Some(tn) = update.track_number {
        tag.set_track(tn);
    } else {
        tag.remove_key(&ItemKey::TrackNumber);
    }
    if let Some(dn) = update.disc_number {
        tag.set_disk(dn);
    } else {
        tag.remove_key(&ItemKey::DiscNumber);
    }

    tagged_file
        .save_to_path(path, WriteOptions::default())
        .map_err(|e| format!("Failed to write tags: {e}"))?;

    let mut updated = track.clone();
    updated.title = update.title.clone();
    updated.artist = update.artist.clone();
    updated.album = update.album.clone();
    updated.album_artist = if update.album_artist.trim().is_empty() {
        update.artist.clone()
    } else {
        update.album_artist.clone()
    };
    updated.genre = update.genre.clone();
    updated.year = update.year.filter(|y| *y > 0);
    updated.track_number = update.track_number;
    updated.disc_number = update.disc_number;
    Ok(updated)
}
