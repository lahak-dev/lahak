# Add a form

Lahak forms combine deserialization, validation, field rendering, and CSRF
protection. This chapter adds a form below the notes list and a POST handler
that inserts a note.

## Form dependencies

Lahak re-exports `axum_csrf`, `serde`, and `validator`, so no extra
`Cargo.toml` dependencies are needed. The `serde` and `validator` derive macros
expect their crate names by default, so point them at Lahak's re-exports with
`#[serde(crate = "lahak::serde")]` and
`#[validate(crate = "lahak::validator")]`.

## Define the form

Create `src/apps/notes/forms.rs`:

```rust,ignore
use lahak::core::forms::{FormErrors, Textarea};
use lahak::serde::Deserialize;
use lahak::validator::Validate;
use lahak::{CsrfProtected, LahakForm};

/// Submitted values for a new note.
#[derive(Default, Deserialize, LahakForm, CsrfProtected, Validate)]
#[serde(crate = "lahak::serde", default)]
#[validate(crate = "lahak::validator")]
pub struct NoteForm {
    /// CSRF token submitted with the form.
    pub authentication_token: String,

    /// Short title.
    #[validate(length(min = 1, max = 200))]
    pub title: String,

    /// Note body.
    #[widget(Textarea::new().rows(6))]
    #[validate(length(min = 1, max = 10_000))]
    pub body: String,

    /// Validation errors collected by the form.
    #[serde(skip)]
    pub _form_errors: Option<FormErrors>,
}
```

The derive generates the field metadata and HTML widgets. `title` uses the
default text input, while `body` uses a textarea. The `authentication_token` and
`_form_errors` names are reserved by the derive and are not rendered as normal
fields.

## Add the insert query

Add a `create` method to the `impl Note` block in `src/apps/notes/models.rs`:

```rust,ignore
/// Insert a note and return the stored row.
pub async fn create(
    pool: &lahak::sqlx::PgPool,
    title: &str,
    body: &str,
) -> Result<Self, lahak::sqlx::Error> {
    let (id, title, body): (i64, String, String) = lahak::sqlx::query_as(
        "INSERT INTO notes (title, body) VALUES ($1, $2) \
         RETURNING id, title, body",
    )
    .bind(title.trim())
    .bind(body)
    .fetch_one(pool)
    .await?;

    Ok(Self { id, title, body })
}
```

`RETURNING` gives the handler the database-assigned `id` and the stored values.

## Handle GET and POST

Update the route in `src/apps/notes/mod.rs` so the same path accepts both
methods:

```rust,ignore
Router::new().route("/", get(routes::index).post(routes::create))
```

Then add `mod forms;` next to the other modules:

```rust,ignore
mod forms;
mod models;
mod routes;
```

Replace `src/apps/notes/routes.rs` with the complete version:

```rust,ignore
use lahak::askama::Template;
use lahak::axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Redirect, Response},
};
use lahak::axum_csrf::CsrfToken;
use lahak::core::extractors::{CsrfProtectedForm, TemplateMeta};
use lahak::core::forms::LahakForm;
use lahak::core::i18n;
use lahak::core::i18n_args;
use lahak::core::state::AppState;
use lahak::core::urls;
use lahak::TemplateResponse;

use super::forms::NoteForm;
use super::models::Note;

/// The notes index template.
#[derive(Template, TemplateResponse)]
#[template(path = "notes/templates/index.html", askama = lahak::askama)]
pub struct IndexTemplate {
    meta: TemplateMeta,
    notes: Vec<Note>,
    form: NoteForm,
}

/// Render the list and an empty form.
pub async fn index(
    State(state): State<AppState>,
    meta: TemplateMeta,
    token: CsrfToken,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let notes = Note::all(&state.db_pool).await.map_err(db_error)?;
    let form = NoteForm {
        authentication_token: token.authenticity_token().unwrap(),
        ..NoteForm::default()
    };

    Ok((token, IndexTemplate { meta, notes, form }))
}

/// Validate and store a submitted note.
pub async fn create(
    State(state): State<AppState>,
    meta: TemplateMeta,
    CsrfProtectedForm(mut form): CsrfProtectedForm<NoteForm>,
) -> Result<Response, (StatusCode, String)> {
    if !form.is_valid() {
        let notes = Note::all(&state.db_pool).await.map_err(db_error)?;
        let template = IndexTemplate { meta, notes, form };
        return Ok((StatusCode::BAD_REQUEST, template).into_response());
    }

    Note::create(&state.db_pool, &form.title, &form.body)
        .await
        .map_err(db_error)?;

    Ok(Redirect::to("/notes").into_response())
}

fn db_error(error: lahak::sqlx::Error) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
}
```

There are three important pieces:

- `CsrfToken` on the GET handler issues the token. Returning `(token, template)`
  also emits the CSRF cookie.
- `CsrfProtectedForm<NoteForm>` verifies the submitted token before `create`
  runs. A missing or invalid token is rejected with `403 Forbidden`.
- `form.is_valid()` runs the `validator` rules and fills `_form_errors`. Invalid
  submissions are rendered again with the submitted values and error messages.

## Render the form

Add the form below the notes list in
`src/apps/notes/templates/index.html`:

```html
{% extends "base.html" %}

{% block title %}Notes{% endblock %}

{% block content %}
  <h1>Notes</h1>

  {% if notes.is_empty() %}
    <p>No notes yet.</p>
  {% else %}
    <ul>
      {% for note in notes %}
        <li id="note-{{ note.id }}">
          <strong>{{ note.title }}</strong>
          <p>{{ note.body }}</p>
        </li>
      {% endfor %}
    </ul>
  {% endif %}

  <h2>Add a note</h2>

  <form method="post" action="/notes">
    <input type="hidden" name="authentication_token"
           value="{{ form.authentication_token }}">

    {% for field in form.fields() %}
      {{ field.render(&meta)|safe }}
    {% endfor %}

    {{ form.render_non_field_errors(&meta)|safe }}

    <button type="submit">Save</button>
  </form>
{% endblock %}
```

`form.fields()` returns the bound fields generated by the derive, and
`field.render(&meta)` renders each widget with its label, help text, and field
errors. The `|safe` filter is intentional here because the widgets escape their
own values.

Restart the server and add a note at <http://127.0.0.1:8000/notes>. Submit an
empty form to see the validation errors preserve your input.

Next: [manage the notes in the admin](05-admin.md).
