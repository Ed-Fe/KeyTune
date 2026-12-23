//! Ler e gravar título, artista, álbum, número da faixa e capa.
//!
//! Só se grava o que a pessoa mudou. O resto do arquivo, inclusive as tags que o
//! KeyTune não mostra, fica como estava.

use std::borrow::Cow;
use std::fs;
use std::path::Path;

use keytune_core::i18n::tr;
use keytune_core::tr;
use lofty::TextEncoding;
use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::{AudioFile, FileType};
use lofty::flac::FlacFile;
use lofty::id3::v2::{AttachedPictureFrame, Frame, FrameId, Id3v2Tag, Id3v2Version, TextInformationFrame};
use lofty::mp4::{Ilst, Mp4File};
use lofty::mpeg::MpegFile;
use lofty::ogg::tag::VorbisComments;
use lofty::ogg::{OggPictureStorage, OpusFile, SpeexFile, VorbisFile};
use lofty::picture::{MimeType, Picture, PictureInformation, PictureType};
use lofty::prelude::Accessor;
use lofty::probe::Probe;

use crate::Result;

const MAX_COVER_BYTES: u64 = 10 * 1024 * 1024;
const EXTENSIONS: [&str; 8] = ["mp3", "flac", "ogg", "oga", "opus", "m4a", "m4b", "mp4"];

pub const TITLE: usize = 0;
pub const ARTIST: usize = 1;
pub const ALBUM: usize = 2;
pub const TRACK: usize = 3;

/// Título, artista, álbum e número da faixa (`3` ou `3/12`), nesta ordem.
pub type Fields = [String; 4];

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Tags {
    pub path: String,
    pub fields: Fields,
    /// O tipo e o tamanho da capa, se houver.
    pub cover: Option<(String, usize)>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum CoverChange {
    #[default]
    Keep,
    Remove,
    Replace(Cover),
}

/// Uma imagem já conferida.
#[derive(Clone, PartialEq)]
pub struct Cover {
    data: Vec<u8>,
    png: bool,
}

impl std::fmt::Debug for Cover {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(formatter, "Cover({} bytes)", self.data.len())
    }
}

impl Cover {
    pub fn load(path: &str) -> Result<Self> {
        let failed = |error: std::io::Error| tr!("Não foi possível abrir a imagem: {error}", error = error);
        if fs::metadata(path).map_err(failed)?.len() > MAX_COVER_BYTES {
            return Err(tr("A imagem é grande demais para ser capa (o limite é 10 MB)."));
        }
        let data = fs::read(path).map_err(failed)?;
        let png = data.starts_with(b"\x89PNG\r\n\x1a\n");
        if !png && !data.starts_with(b"\xff\xd8\xff") {
            return Err(tr("A capa precisa ser uma imagem JPEG ou PNG."));
        }
        Ok(Self { data, png })
    }

    /// "JPEG" e "120 KB".
    pub fn describe(&self) -> (String, String) {
        (if self.png { "PNG" } else { "JPEG" }.to_owned(), size_text(self.data.len()))
    }

    fn picture(&self) -> Picture {
        let mime = if self.png { MimeType::Png } else { MimeType::Jpeg };
        Picture::unchecked(self.data.clone()).pic_type(PictureType::CoverFront).mime_type(mime).build()
    }
}

/// O que gravar num arquivo. `None` deixa o campo; vazio tira a tag.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Changes {
    pub fields: [Option<String>; 4],
    pub cover: CoverChange,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.fields.iter().all(Option::is_none) && self.cover == CoverChange::Keep
    }
}

pub fn is_taggable(path: &str) -> bool {
    let extension = Path::new(path).extension().map(|text| text.to_string_lossy().to_lowercase());
    !path.contains("://") && extension.is_some_and(|extension| EXTENSIONS.contains(&extension.as_str()))
}

/// O número e o total de `3/12`. `None` se o texto não serve.
pub fn parse_track(text: &str) -> Option<(u32, Option<u32>)> {
    let number = |text: &str| {
        let text = text.trim();
        let valid = (1..=4).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit());
        text.parse::<u32>().ok().filter(|number| valid && *number > 0)
    };
    match text.split_once('/') {
        Some((first, total)) => Some((number(first)?, Some(number(total)?))),
        None => Some((number(text)?, None)),
    }
}

/// `03/12` vira `3/12`; um texto estranho fica como veio.
fn track_text(text: &str) -> String {
    match parse_track(text) {
        Some((number, Some(total))) => format!("{number}/{total}"),
        Some((number, None)) => number.to_string(),
        None => text.trim().to_owned(),
    }
}

pub fn size_text(bytes: usize) -> String {
    let megabytes = bytes as f64 / (1024.0 * 1024.0);
    if megabytes < 1.0 {
        return tr!("{size} KB", size = ((bytes as f64 / 1024.0).round() as i64).max(1));
    }
    tr!("{size} MB", size = format!("{megabytes:.1}").trim_end_matches(".0"))
}

/// Uma frase sobre as capas dos arquivos.
pub fn cover_summary(files: &[Tags]) -> String {
    let with_cover: Vec<&(String, usize)> = files.iter().filter_map(|tags| tags.cover.as_ref()).collect();
    match (with_cover.as_slice(), files.len()) {
        ([], 0 | 1) => tr("Sem capa."),
        ([], _) => tr("Nenhum dos arquivos tem capa."),
        ([(kind, size)], 1) => {
            let kind = if kind.is_empty() { tr("imagem") } else { kind.clone() };
            tr!("Tem capa {kind} de {size}.", kind = kind, size = size_text(*size))
        }
        (found, total) if found.len() == total => tr("Todos os arquivos têm capa."),
        (found, total) => tr!("{count} de {total} arquivos têm capa.", count = found.len(), total = total),
    }
}

/// O que cada formato sabe fazer com os campos.
trait Edit {
    fn read(&self) -> (Fields, Option<(String, usize)>);
    fn write(&mut self, changes: &Changes);
}

/// Os três campos de texto. O primeiro valor vale, como na lista.
fn read_texts(tag: &impl Accessor) -> Fields {
    let first = |value: Option<Cow<str>>| value.and_then(|text| Some(text.split('\0').next()?.trim().to_owned()));
    [first(tag.title()), first(tag.artist()), first(tag.album()), None].map(Option::unwrap_or_default)
}

fn write_texts(tag: &mut impl Accessor, changes: &Changes) {
    let clean = |field: usize| changes.fields[field].as_ref().map(|text| text.trim().to_owned());
    match clean(TITLE) {
        Some(text) if text.is_empty() => tag.remove_title(),
        Some(text) => tag.set_title(text),
        None => {}
    }
    match clean(ARTIST) {
        Some(text) if text.is_empty() => tag.remove_artist(),
        Some(text) => tag.set_artist(text),
        None => {}
    }
    match clean(ALBUM) {
        Some(text) if text.is_empty() => tag.remove_album(),
        Some(text) => tag.set_album(text),
        None => {}
    }
}

fn describe(picture: &Picture) -> (String, usize) {
    let kind = match picture.mime_type() {
        Some(MimeType::Jpeg) => "JPEG",
        Some(MimeType::Png) => "PNG",
        _ => "",
    };
    (kind.to_owned(), picture.data().len())
}

/// A capa da frente ou, sem ela, a primeira imagem.
fn front<'a>(pictures: impl Iterator<Item = &'a Picture> + Clone) -> Option<(String, usize)> {
    let mut all = pictures.clone();
    pictures.clone().find(|picture| picture.pic_type() == PictureType::CoverFront).or_else(|| all.next()).map(describe)
}

const TRCK: FrameId<'static> = FrameId::Valid(Cow::Borrowed("TRCK"));
const APIC: FrameId<'static> = FrameId::Valid(Cow::Borrowed("APIC"));

impl Edit for Id3v2Tag {
    fn read(&self) -> (Fields, Option<(String, usize)>) {
        let mut fields = read_texts(self);
        fields[TRACK] = self.get_text(&TRCK).unwrap_or_default().split('\0').next().unwrap_or_default().to_owned();
        let pictures: Vec<&Picture> = self
            .into_iter()
            .filter_map(|frame| if let Frame::Picture(frame) = frame { Some(&*frame.picture) } else { None })
            .collect();
        (fields, front(pictures.into_iter()))
    }

    fn write(&mut self, changes: &Changes) {
        write_texts(self, changes);
        if let Some(track) = &changes.fields[TRACK] {
            let _ = self.remove(&TRCK);
            if !track.is_empty() {
                self.insert(Frame::Text(TextInformationFrame::new(TRCK, TextEncoding::UTF8, track_text(track))));
            }
        }
        if changes.cover != CoverChange::Keep {
            let _ = self.remove(&APIC);
        }
        if let CoverChange::Replace(cover) = &changes.cover {
            self.insert(Frame::Picture(AttachedPictureFrame::new(TextEncoding::UTF8, cover.picture())));
        }
    }
}

fn read_vorbis(tag: &VorbisComments) -> Fields {
    let mut fields = read_texts(tag);
    let first = |names: &[&str]| names.iter().find_map(|name| tag.get(name)).unwrap_or_default().trim().to_owned();
    let (number, total) = (first(&["TRACKNUMBER"]), first(&["TRACKTOTAL", "TOTALTRACKS"]));
    let joined = !number.is_empty() && !total.is_empty() && !number.contains('/');
    fields[TRACK] = if joined { format!("{number}/{total}") } else { number };
    fields
}

fn write_vorbis(tag: &mut VorbisComments, changes: &Changes) {
    write_texts(tag, changes);
    if let Some(track) = &changes.fields[TRACK] {
        for name in ["TRACKNUMBER", "TRACKTOTAL", "TOTALTRACKS"] {
            drop(tag.remove(name));
        }
        if let Some((number, total)) = parse_track(track) {
            tag.insert("TRACKNUMBER".into(), number.to_string());
            if let Some(total) = total {
                tag.insert("TRACKTOTAL".into(), total.to_string());
            }
        }
    }
}

fn write_pictures(storage: &mut impl OggPictureStorage, changes: &Changes) {
    if changes.cover != CoverChange::Keep {
        drop(storage.remove_pictures());
    }
    if let CoverChange::Replace(cover) = &changes.cover {
        let picture = cover.picture();
        // O tamanho e as cores só informam: uma imagem estranha entra sem eles.
        let information = PictureInformation::from_picture(&picture).unwrap_or_default();
        let _ = storage.insert_picture(picture, Some(information));
    }
}

impl Edit for VorbisComments {
    fn read(&self) -> (Fields, Option<(String, usize)>) {
        (read_vorbis(self), front(self.pictures().iter().map(|(picture, _)| picture)))
    }

    fn write(&mut self, changes: &Changes) {
        write_vorbis(self, changes);
        write_pictures(self, changes);
        if changes.cover != CoverChange::Keep {
            // O jeito antigo de guardar a capa.
            drop(self.remove("COVERART"));
            drop(self.remove("COVERARTMIME"));
        }
    }
}

impl Edit for Ilst {
    fn read(&self) -> (Fields, Option<(String, usize)>) {
        let mut fields = read_texts(self);
        fields[TRACK] = match (self.track().filter(|n| *n > 0), self.track_total().filter(|n| *n > 0)) {
            (Some(number), Some(total)) => format!("{number}/{total}"),
            (Some(number), None) => number.to_string(),
            _ => String::new(),
        };
        let cover = self.pictures().and_then(|mut pictures| pictures.next()).map(describe);
        (fields, cover)
    }

    fn write(&mut self, changes: &Changes) {
        write_texts(self, changes);
        if let Some(track) = &changes.fields[TRACK] {
            self.remove_track();
            self.remove_track_total();
            // Tirar o total pode deixar um par vazio para trás.
            self.remove_track();
            if let Some((number, total)) = parse_track(track) {
                self.set_track(number);
                if let Some(total) = total {
                    self.set_track_total(total);
                }
            }
        }
        if changes.cover != CoverChange::Keep {
            self.remove_pictures();
        }
        if let CoverChange::Replace(cover) = &changes.cover {
            self.insert_picture(cover.picture());
        }
    }
}

type Outcome<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Lê as tags e, com `changes`, grava e devolve como ficaram.
fn edit(path: &str, changes: Option<&Changes>) -> Outcome<(Fields, Option<(String, usize)>)> {
    let mut kind = Probe::open(path)?.guess_file_type()?.file_type();
    if kind.is_none() {
        kind = FileType::from_path(path);
    }
    let mut file = fs::OpenOptions::new().read(true).write(changes.is_some()).open(path)?;
    let options = ParseOptions::new().read_properties(false);
    let save = WriteOptions::default();
    macro_rules! ogg {
        ($format:ty) => {{
            let mut audio = <$format>::read_from(&mut file, options)?;
            if let Some(changes) = changes {
                audio.vorbis_comments_mut().write(changes);
                audio.save_to_path(path, save)?;
            }
            audio.vorbis_comments().read()
        }};
    }
    Ok(match kind {
        Some(FileType::Mpeg) => {
            let mut audio = MpegFile::read_from(&mut file, options)?;
            if let Some(changes) = changes {
                let newest = audio.id3v2().is_some_and(|tag| tag.original_version() == Id3v2Version::V4);
                if audio.id3v2().is_none() {
                    audio.set_id3v2(Id3v2Tag::new());
                }
                if let Some(tag) = audio.id3v2_mut() {
                    tag.write(changes);
                }
                // A tag antiga do fim do arquivo não pode dizer outra coisa.
                if let Some(tag) = audio.id3v1_mut() {
                    write_texts(tag, changes);
                }
                // A 2.3 é a que o Windows e os aparelhos mais antigos leem.
                audio.save_to_path(path, WriteOptions::default().use_id3v23(!newest))?;
            }
            audio.id3v2().map(Edit::read).unwrap_or_default()
        }
        Some(FileType::Flac) => {
            let mut audio = FlacFile::read_from(&mut file, options)?;
            if let Some(changes) = changes {
                if audio.vorbis_comments().is_none() {
                    audio.set_vorbis_comments(VorbisComments::default());
                }
                if let Some(tag) = audio.vorbis_comments_mut() {
                    write_vorbis(tag, changes);
                }
                write_pictures(&mut audio, changes);
                audio.save_to_path(path, save)?;
            }
            let fields = audio.vorbis_comments().map(read_vorbis).unwrap_or_default();
            (fields, front(audio.pictures().iter().map(|(picture, _)| picture)))
        }
        Some(FileType::Vorbis) => ogg!(VorbisFile),
        Some(FileType::Opus) => ogg!(OpusFile),
        Some(FileType::Speex) => ogg!(SpeexFile),
        Some(FileType::Mp4) => {
            let mut audio = Mp4File::read_from(&mut file, options)?;
            if let Some(changes) = changes {
                if audio.ilst().is_none() {
                    audio.set_ilst(Ilst::new());
                }
                if let Some(tag) = audio.ilst_mut() {
                    tag.write(changes);
                }
                audio.save_to_path(path, save)?;
            }
            audio.ilst().map(Edit::read).unwrap_or_default()
        }
        _ => return Err(tr("Este tipo de arquivo não aceita tags.").into()),
    })
}

pub fn read(path: &str) -> Result<Tags> {
    if !Path::new(path).is_file() {
        return Err(tr("O arquivo não foi encontrado."));
    }
    let (mut fields, cover) =
        edit(path, None).map_err(|error| tr!("Não foi possível ler as tags: {error}", error = error))?;
    fields[TRACK] = track_text(&fields[TRACK]);
    Ok(Tags { path: path.to_owned(), fields, cover })
}

pub fn write(path: &str, changes: &Changes) -> Result<()> {
    if changes.is_empty() {
        return Ok(());
    }
    if changes.fields[TRACK].as_ref().is_some_and(|text| !text.is_empty() && parse_track(text).is_none()) {
        return Err(tr("O número da faixa precisa ser um número, como 3 ou 3/12."));
    }
    // Conferido antes: no meio da gravação já seria tarde.
    if let Err(error) = fs::OpenOptions::new().write(true).open(path) {
        return Err(match error.kind() {
            std::io::ErrorKind::PermissionDenied => {
                tr("O arquivo está protegido contra gravação ou aberto em outro programa.")
            }
            _ => tr!("Não foi possível gravar o arquivo: {error}", error = error),
        });
    }
    edit(path, Some(changes)).map(drop).map_err(|error| tr!("Não foi possível gravar as tags: {error}", error = error))
}

/// Copia as imagens de um Ogg para outro: o FFmpeg não as grava.
pub(crate) fn copy_pictures(from: &str, to: &str) -> Outcome<()> {
    fn read(path: &str) -> Outcome<(FileType, VorbisComments)> {
        let kind = Probe::open(path)?.guess_file_type()?.file_type().ok_or("ogg")?;
        let mut file = fs::File::open(path)?;
        let options = ParseOptions::new().read_properties(false);
        let tags = match kind {
            FileType::Opus => OpusFile::read_from(&mut file, options)?.vorbis_comments().clone(),
            _ => VorbisFile::read_from(&mut file, options)?.vorbis_comments().clone(),
        };
        Ok((kind, tags))
    }
    let (_, source) = read(from)?;
    let (_, mut target) = read(to)?;
    for (picture, information) in source.pictures() {
        target.insert_picture(picture.clone(), Some(*information))?;
    }
    lofty::prelude::TagExt::save_to_path(&target, to, WriteOptions::default())?;
    Ok(())
}

/// O valor que todos os arquivos têm. `None` quando eles diferem.
pub fn common(files: &[Tags], field: usize) -> Option<String> {
    let first = files.first().map(|tags| tags.fields[field].clone()).unwrap_or_default();
    files.iter().all(|tags| tags.fields[field] == first).then_some(first)
}

/// O que a pessoa pediu na janela.
#[derive(Debug, Clone, Default)]
pub struct Edited {
    /// Vazio deixa o campo como está.
    pub fields: Fields,
    pub clear: [bool; 4],
    pub number_in_order: bool,
    pub cover: CoverChange,
}

/// O que muda em cada arquivo. Quem já está certo fica de fora.
pub fn plan(files: &[Tags], edited: &Edited) -> Vec<(String, Changes)> {
    let wanted = |tags: &Tags, position: usize, field: usize| {
        if field == TRACK && edited.number_in_order {
            // Mantém o total que o arquivo já tinha, se couber.
            let total = parse_track(&tags.fields[TRACK]).and_then(|(_, total)| total);
            return Some(match total.filter(|total| *total as usize >= position) {
                Some(total) => format!("{position}/{total}"),
                None => position.to_string(),
            });
        }
        if edited.clear[field] {
            return Some(String::new());
        }
        let text = edited.fields[field].trim();
        let changed = !text.is_empty() && common(files, field).as_deref() != Some(text);
        changed.then(|| if field == TRACK { track_text(text) } else { text.to_owned() })
    };
    let change = |(index, tags): (usize, &Tags)| {
        let fields = [TITLE, ARTIST, ALBUM, TRACK]
            .map(|field| wanted(tags, index + 1, field).filter(|text| *text != tags.fields[field]));
        let cover = match &edited.cover {
            CoverChange::Remove if tags.cover.is_none() => CoverChange::Keep,
            cover => cover.clone(),
        };
        (tags.path.clone(), Changes { fields, cover })
    };
    files.iter().enumerate().map(change).filter(|(_, changes)| !changes.is_empty()).collect()
}

/// O nome na lista: "Artista — Título", sem repetir o artista.
pub fn label(path: &str, title: &str, artist: &str) -> String {
    if title.is_empty() {
        return keytune_core::paths::display_name(path).to_owned();
    }
    if artist.is_empty() || title.to_lowercase().contains(&artist.to_lowercase()) {
        return title.to_owned();
    }
    format!("{artist} — {title}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffmpeg::Ffmpeg;
    use keytune_net::youtube::command;

    #[test]
    fn plans_only_what_changes() {
        let tags = |path: &str, title: &str, track: &str, cover: bool| Tags {
            path: path.into(),
            fields: [title.into(), "Ana".into(), String::new(), track.into()],
            cover: cover.then(|| ("PNG".into(), 10)),
        };
        let files = [tags("a", "Um", "7/12", true), tags("b", "Dois", "", false)];
        assert_eq!((common(&files, ARTIST), common(&files, TITLE)), (Some("Ana".into()), None));
        assert!(
            plan(&files, &Edited { fields: ["".into(), "Ana".into(), "".into(), "".into()], ..Edited::default() })
                .is_empty()
        );
        let edited = Edited {
            number_in_order: true,
            clear: [true, false, false, true],
            cover: CoverChange::Remove,
            ..Edited::default()
        };
        let plan = plan(&files, &edited);
        assert_eq!(plan[0].1.fields, [Some("".into()), None, None, Some("1/12".into())]);
        assert_eq!(plan[1].1.fields[TRACK], Some("2".into()));
        assert_eq!((&plan[0].1.cover, &plan[1].1.cover), (&CoverChange::Remove, &CoverChange::Keep));
        assert_eq!(label("/x/a.mp3", "Ana - Um", "ana"), "Ana - Um");
        assert_eq!((label("/x/a.mp3", "", "Ana"), label("a", "Um", "Ana")), ("a.mp3".into(), "Ana — Um".into()));
        for bad in ["", "0", "3/", "a", "3/0", "12345", "+3"] {
            assert_eq!(parse_track(bad), None, "{bad}");
        }
        assert_eq!(parse_track(" 03 / 12 "), Some((3, Some(12))));
    }

    #[test]
    fn every_format_keeps_what_was_not_touched() {
        let folder = tempfile::tempdir().unwrap();
        let Some(ffmpeg) = Ffmpeg::find(folder.path()) else { return };
        let make = |arguments: &[&str], name: &str| {
            let path = folder.path().join(name).to_string_lossy().into_owned();
            let done = command(&ffmpeg.ffmpeg())
                .args(["-loglevel", "error", "-y", "-f", "lavfi"])
                .args(arguments)
                .arg(&path)
                .output();
            assert!(done.unwrap().status.success(), "{name}");
            path
        };
        let image = make(&["-i", "color=c=red:s=64x64", "-frames:v", "1"], "capa.png");
        let cover = Cover::load(&image).unwrap();
        for name in ["a.mp3", "a.flac", "a.ogg", "a.opus", "a.m4a"] {
            let codec = if name == "a.ogg" { "libvorbis" } else { "copy" };
            let mut arguments = vec!["-i", "sine=d=1", "-metadata", "title=Velho", "-metadata", "genre=Samba"];
            if codec != "copy" {
                arguments.extend(["-c:a", codec]);
            }
            let path = make(&arguments, name);
            assert_eq!(read(&path).unwrap().fields[TITLE], "Velho", "{name}");
            let fields = [Some("Canção 日本".into()), Some("Ana".into()), None, Some("03/12".into())];
            write(&path, &Changes { fields, cover: CoverChange::Replace(cover.clone()) }).unwrap();
            let tags = read(&path).unwrap();
            assert_eq!(tags.fields, ["Canção 日本", "Ana", "", "3/12"], "{name}");
            assert_eq!(tags.cover, Some(("PNG".into(), cover.data.len())), "{name}");
            let info = crate::ffmpeg::probe(&ffmpeg, Path::new(&path)).unwrap();
            assert!((info.seconds - 1.0).abs() < 0.2, "{name}: {}", info.seconds);
            let raw = command(&ffmpeg.folder().join(if cfg!(windows) { "ffprobe.exe" } else { "ffprobe" }))
                .args(["-v", "error", "-show_entries", "format_tags:stream_tags", &path])
                .output()
                .unwrap();
            assert!(String::from_utf8_lossy(&raw.stdout).contains("Samba"), "{name}");
            let fields = [None, Some(String::new()), None, Some(String::new())];
            write(&path, &Changes { fields, cover: CoverChange::Remove }).unwrap();
            let tags = read(&path).unwrap();
            assert_eq!((tags.fields, tags.cover), (["Canção 日本", "", "", ""].map(String::from), None), "{name}");
        }
        assert!(Cover::load(&folder.path().join("a.mp3").to_string_lossy()).is_err());
        assert!(read(&image).is_err());
    }
}
