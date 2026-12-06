"""Editor de tags: ler e gravar título, artista, álbum, faixa e capa em cada formato."""

from __future__ import annotations

import os
import pathlib
import shutil
import sys
import tempfile
import unittest


PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_ROOT = PROJECT_ROOT / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

try:
    import mutagen  # noqa: F401
except ImportError as exc:  # pragma: no cover - dependência ausente
    raise unittest.SkipTest(f"mutagen indisponível: {exc}")

from player.tags.editor import (
    COVER_KEEP,
    COVER_REMOVE,
    COVER_REPLACE,
    FIELD_ALBUM,
    FIELD_ARTIST,
    FIELD_TITLE,
    FIELD_TRACK,
    MIME_JPEG,
    MIME_PNG,
    Cover,
    FileTags,
    TagChanges,
    TagError,
    apply_plan,
    cover_mime_for,
    cover_summary,
    initial_field_values,
    is_taggable,
    load_cover_image,
    parse_track,
    plan_changes,
    read_tags,
    write_tags,
)


FIXTURES = PROJECT_ROOT / "tests" / "fixtures" / "tags"
FORMATS = ("mp3", "flac", "ogg", "opus", "m4a")
JPEG = b"\xff\xd8\xff\xe0" + b"capa-jpeg" * 20
PNG = b"\x89PNG\r\n\x1a\n" + b"capa-png" * 20


class _TempFiles(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.folder = self._tmp.name

    def tearDown(self):
        self._tmp.cleanup()

    def copy(self, extension, name="faixa"):
        target = os.path.join(self.folder, f"{name}.{extension}")
        shutil.copyfile(FIXTURES / f"silence.{extension}", target)
        return target


class FormatRoundTripTests(_TempFiles):
    def test_every_format_keeps_the_four_fields_and_the_cover(self):
        for extension in FORMATS:
            with self.subTest(extension=extension):
                path = self.copy(extension)
                write_tags(
                    path,
                    TagChanges(
                        fields={
                            FIELD_TITLE: "Canção do Mar",
                            FIELD_ARTIST: "Dulce Pontes",
                            FIELD_ALBUM: "Lágrimas",
                            FIELD_TRACK: "03/12",
                        },
                        cover_action=COVER_REPLACE,
                        cover=Cover(JPEG, MIME_JPEG),
                    ),
                )

                tags = read_tags(path)

                self.assertEqual(tags.title, "Canção do Mar")
                self.assertEqual(tags.artist, "Dulce Pontes")
                self.assertEqual(tags.album, "Lágrimas")
                self.assertEqual(tags.track, "3/12")
                self.assertEqual(tags.cover_mime, MIME_JPEG)
                self.assertEqual(tags.cover_size, len(JPEG))

    def test_only_the_changed_field_is_touched(self):
        for extension in FORMATS:
            with self.subTest(extension=extension):
                path = self.copy(extension)
                write_tags(path, TagChanges(fields={FIELD_TITLE: "Um", FIELD_ARTIST: "Alguém"}))

                write_tags(path, TagChanges(fields={FIELD_TITLE: "Dois"}))

                tags = read_tags(path)
                self.assertEqual((tags.title, tags.artist), ("Dois", "Alguém"))

    def test_an_emptied_field_and_a_removed_cover_leave_the_file(self):
        for extension in FORMATS:
            with self.subTest(extension=extension):
                path = self.copy(extension)
                write_tags(
                    path,
                    TagChanges(
                        fields={FIELD_ALBUM: "Álbum", FIELD_TRACK: "5"},
                        cover_action=COVER_REPLACE,
                        cover=Cover(PNG, MIME_PNG),
                    ),
                )
                self.assertEqual(read_tags(path).cover_mime, MIME_PNG)

                write_tags(path, TagChanges(fields={FIELD_ALBUM: "", FIELD_TRACK: ""}, cover_action=COVER_REMOVE))

                tags = read_tags(path)
                self.assertEqual((tags.album, tags.track), ("", ""))
                self.assertFalse(tags.has_cover)

    def test_replacing_the_cover_leaves_a_single_image(self):
        path = self.copy("flac")
        write_tags(path, TagChanges(cover_action=COVER_REPLACE, cover=Cover(PNG, MIME_PNG)))
        write_tags(path, TagChanges(cover_action=COVER_REPLACE, cover=Cover(JPEG, MIME_JPEG)))

        from mutagen.flac import FLAC

        self.assertEqual(len(FLAC(path).pictures), 1)
        self.assertEqual(read_tags(path).cover_mime, MIME_JPEG)

    def test_an_mp3_without_tags_gets_id3_2_3_and_one_with_2_4_keeps_it(self):
        from mutagen.id3 import ID3, TIT2

        path = self.copy("mp3")
        write_tags(path, TagChanges(fields={FIELD_TITLE: "Ação"}))
        self.assertEqual(ID3(path).version[:2], (2, 3))
        self.assertEqual(read_tags(path).title, "Ação")

        other = self.copy("mp3", "outra")
        id3 = ID3()
        id3.add(TIT2(encoding=3, text=["Velho"]))
        id3.save(other, v2_version=4)
        write_tags(other, TagChanges(fields={FIELD_ARTIST: "Novo"}))
        self.assertEqual(ID3(other).version[:2], (2, 4))
        self.assertEqual(read_tags(other).title, "Velho")

    def test_an_invalid_track_number_is_refused_and_nothing_is_written(self):
        path = self.copy("mp3")
        with self.assertRaises(TagError):
            write_tags(path, TagChanges(fields={FIELD_TITLE: "X", FIELD_TRACK: "três"}))
        self.assertEqual(read_tags(path).title, "")

    def test_a_damaged_file_gives_a_readable_error(self):
        path = os.path.join(self.folder, "estragado.flac")
        with open(path, "wb") as damaged:
            damaged.write(b"nada de flac aqui")
        with self.assertRaises(TagError) as raised:
            read_tags(path)
        self.assertTrue(str(raised.exception))


class TrackAndCoverTests(_TempFiles):
    def test_track_parsing(self):
        self.assertEqual(parse_track("3"), (3, None))
        self.assertEqual(parse_track(" 03 / 12 "), (3, 12))
        self.assertEqual(parse_track(""), (None, None))
        self.assertIsNone(parse_track("0"))
        self.assertIsNone(parse_track("3/0"))
        self.assertIsNone(parse_track("faixa 3"))

    def test_cover_type_comes_from_the_bytes(self):
        self.assertEqual(cover_mime_for(JPEG), MIME_JPEG)
        self.assertEqual(cover_mime_for(PNG), MIME_PNG)
        self.assertEqual(cover_mime_for(b"GIF89a"), "")

    def test_loading_a_cover_image(self):
        image = os.path.join(self.folder, "capa.png")
        with open(image, "wb") as image_file:
            image_file.write(PNG)
        self.assertEqual(load_cover_image(image), Cover(PNG, MIME_PNG))

        not_image = os.path.join(self.folder, "capa.gif")
        with open(not_image, "wb") as image_file:
            image_file.write(b"GIF89a....")
        with self.assertRaises(TagError):
            load_cover_image(not_image)
        with self.assertRaises(TagError):
            load_cover_image(os.path.join(self.folder, "nao-existe.jpg"))

    def test_which_files_are_accepted(self):
        self.assertTrue(is_taggable("C:\\Música\\faixa.MP3"))
        self.assertTrue(is_taggable("/musica/faixa.opus"))
        self.assertFalse(is_taggable("/musica/faixa.wav"))
        self.assertFalse(is_taggable("https://exemplo.com/faixa.mp3"))
        self.assertFalse(is_taggable(""))


def _tags(path, **values):
    return FileTags(path, **values)


class PlanTests(unittest.TestCase):
    def test_initial_values_show_what_every_file_shares(self):
        files = [_tags("a", artist="Banda", album="Disco", title="Um"), _tags("b", artist="Banda", album="Outro")]
        initial = initial_field_values(files)
        self.assertEqual(initial[FIELD_ARTIST], ("Banda", False))
        self.assertEqual(initial[FIELD_ALBUM], ("", True))
        self.assertEqual(initial[FIELD_TRACK], ("", False))

    def test_a_field_left_as_it_was_is_not_written(self):
        files = [_tags("a", album="Disco", title="Um"), _tags("b", album="Outro", title="Dois")]
        plan = plan_changes(files, {FIELD_TITLE: "", FIELD_ALBUM: "", FIELD_ARTIST: "Banda", FIELD_TRACK: ""})
        self.assertEqual([(path, changes.fields) for path, changes in plan], [
            ("a", {FIELD_ARTIST: "Banda"}),
            ("b", {FIELD_ARTIST: "Banda"}),
        ])

    def test_emptying_a_shared_field_keeps_it(self):
        files = [_tags("a", artist="Banda"), _tags("b", artist="Banda")]
        self.assertEqual(plan_changes(files, {FIELD_ARTIST: "  "}), [])

    def test_explicit_clear_removes_mixed_values_without_touching_other_fields(self):
        files = [
            _tags("a", artist="Um", title="Primeira", album="Disco"),
            _tags("b", artist="Outro", title="Segunda", album="Disco"),
            _tags("c", title="Terceira", album="Disco"),
        ]
        plan = plan_changes(files, {}, clear_fields={FIELD_ARTIST})
        self.assertEqual([(path, changes.fields) for path, changes in plan], [
            ("a", {FIELD_ARTIST: ""}),
            ("b", {FIELD_ARTIST: ""}),
        ])

    def test_edit_only_the_selected_track(self):
        files = [_tags("a", artist="Um", track="01"), _tags("b", artist="Outro", track="02")]
        plan = plan_changes([files[1]], {FIELD_ARTIST: "Novo", FIELD_TRACK: "02"})
        self.assertEqual([(path, changes.fields) for path, changes in plan], [("b", {FIELD_ARTIST: "Novo"})])

    def test_numbering_takes_precedence_over_explicit_clear(self):
        files = [_tags("a", track="7/12"), _tags("b", track="3")]
        plan = plan_changes(files, {}, clear_fields={FIELD_TRACK}, number_in_order=True)
        self.assertEqual([changes.fields for _path, changes in plan], [{FIELD_TRACK: "1/12"}, {FIELD_TRACK: "2"}])

    def test_files_that_already_have_the_value_are_left_alone(self):
        files = [_tags("a", album="Disco"), _tags("b", album="Disco")]
        plan = plan_changes([files[0]], {FIELD_ALBUM: "Disco"})
        self.assertEqual(plan, [])

    def test_numbering_in_list_order(self):
        files = [_tags("a", track="7"), _tags("b", track="2"), _tags("c", track="3")]
        plan = plan_changes(files, {FIELD_TRACK: ""}, number_in_order=True)
        self.assertEqual([(path, changes.fields) for path, changes in plan], [
            ("a", {FIELD_TRACK: "1"}),
        ])

    def test_numbering_keeps_the_total_the_file_had(self):
        files = [_tags("a", track="2/12"), _tags("b", track="2/12"), _tags("c", track="9/2")]
        plan = plan_changes(files, {FIELD_TRACK: "2/12"}, number_in_order=True)
        # "a" passa a 1/12; "b" já é 2/12; o total 2 de "c" não comporta a faixa 3.
        self.assertEqual([(path, changes.fields) for path, changes in plan], [
            ("a", {FIELD_TRACK: "1/12"}),
            ("c", {FIELD_TRACK: "3"}),
        ])

    def test_apply_plan_stops_between_files_when_asked(self):
        written_paths = []
        stop_after_first = lambda: len(written_paths) >= 1  # noqa: E731

        written, failures = apply_plan(
            [("a", TagChanges({FIELD_TITLE: "x"})), ("b", TagChanges({FIELD_TITLE: "y"}))],
            write=lambda path, _changes: written_paths.append(path),
            should_stop=stop_after_first,
        )
        self.assertEqual((written, failures), (["a"], []))

    def test_removing_the_cover_skips_files_without_one(self):
        files = [_tags("a", cover_mime=MIME_JPEG, cover_size=10), _tags("b")]
        plan = plan_changes(files, {}, cover_action=COVER_REMOVE)
        self.assertEqual([(path, changes.cover_action) for path, changes in plan], [("a", COVER_REMOVE)])
        replace = plan_changes(files, {}, cover_action=COVER_REPLACE, cover=Cover(JPEG, MIME_JPEG))
        self.assertEqual(len(replace), 2)
        self.assertEqual(plan_changes(files, {}, cover_action=COVER_KEEP), [])

    def test_apply_plan_reports_each_failure(self):
        def write(path, _changes):
            if path == "b":
                raise TagError("protegido")

        written, failures = apply_plan(
            [("a", TagChanges({FIELD_TITLE: "x"})), ("b", TagChanges({FIELD_TITLE: "y"}))], write=write
        )
        self.assertEqual(written, ["a"])
        self.assertEqual(failures, [("b", "protegido")])

    def test_cover_summary(self):
        self.assertEqual(cover_summary([_tags("a")]), "Sem capa.")
        self.assertEqual(cover_summary([_tags("a", cover_mime=MIME_JPEG, cover_size=2048)]), "Tem capa JPEG de 2 KB.")
        self.assertEqual(
            cover_summary([_tags("a", cover_mime=MIME_PNG, cover_size=5), _tags("b")]), "1 de 2 arquivos têm capa."
        )


if __name__ == "__main__":
    unittest.main()
