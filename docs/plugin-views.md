# Portable plugin views, preview v1

The plugin defines what a view does. It returns a JSON description and receives
actions; KeyTune owns the surrounding window, native widgets, focus, screen
reader announcements, and permission prompts. No plugin HTML, widget pointer,
window handle, executable string, or direct UI API is accepted. This slice is
not wired to the player or to downloadable plugins.

For example, a search plugin may return:

```json
{
  "version": 1,
  "id": "search",
  "title": "Buscar no arquivo",
  "controls": [
    {"id": "heading", "kind": "heading", "label": "Arquivo de demonstração"},
    {"id": "query", "kind": "text", "label": "Pesquisar mídia", "value": ""},
    {"id": "audios", "kind": "checkbox", "label": "Somente áudio", "value": false},
    {"id": "submit", "kind": "button", "label": "Pesquisar"}
  ]
}
```

Use stable IDs across updates, not labels or numerical list offsets. Translate
labels as regular plugin strings. The options for `select` and `list` are
`[{"id":"track","label":"Nome da faixa"}]`; a select starts with a valid option
ID, while a list may initially have no selection. A selected option generates
`{"viewId":"search","controlId":"results","type":"change","value":"track"}`.
Text and checkbox changes send a string and boolean, respectively. A button
sends `{"viewId":"search","controlId":"submit","type":"activate"}`. These are
descriptions of user activity, not authorizations. Selecting a row is not the
same as explicitly playing or downloading something: expose a button for that
action. `heading` and `label` send no events; disabled controls cannot send
events. Initial values do not count as user actions.

Both validators reject unknown fields, malformed types and duplicate IDs
before making widgets. IDs match `[A-Za-z][A-Za-z0-9_-]{0,47}`. There are at most 32
controls and 30 choices per select or list; labels are limited to 120 UTF-16
units, text input to 512, total description text to 8,192 units. Visible
single-line strings must not contain control characters or bidi overrides;
plain Unicode is supported. The message layer must also cap bytes before
decoding JSON and reject duplicate object keys.

The Windows renderer creates native wx controls in description order and puts
their visible labels immediately before unnamed inputs for MSAA. Android
connects the visible label to the native input and marks semantic headings.
Neither renderer takes focus or navigates. Your host invokes these renderers
from its UI thread and forwards validated events asynchronously. It must
coalesce ordinary text edits, bound IPC, scope actions to the active instance,
protect host consent dialogs, and preserve focus by stable ID when updating.
The preview builds a new view and does not implement live replacement,
scroll restoration, automatic playback, or app-owned consent dialogs.

Before activation, run the Windows accessibility audit and verify NVDA keyboard
traversal and Android TalkBack with a real screen, including labels and update
focus. The Android instrumentation smoke test only checks widgets and events;
it does not simulate a screen reader or guarantee OS accessibility behavior.

The two native renderer tests consume one shared screen and expected event
sequence, so Windows and Android cannot silently diverge on this example.
