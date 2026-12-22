# Store data in PostgreSQL

Lahak does not hide SQL behind an ORM. Apps declare migrations and write the
queries they need. This chapter adds a `notes` table, a migration, and a query
that renders the notes on the index page.

## Use `sqlx` from Lahak

Lahak re-exports its SQL client as `lahak::sqlx`, so the site can query
PostgreSQL without adding `sqlx` to its `Cargo.toml`. The generated site
depends only on `lahak` (and `lahak-assets-build` in its build script).

## Write the migration

Create two files below `src/apps/notes/migrations/`:

```sql
-- src/apps/notes/migrations/0001_create_notes.up.sql
CREATE TABLE notes (
    id BIGSERIAL PRIMARY KEY,
    title TEXT NOT NULL,
    body TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
```

```sql
-- src/apps/notes/migrations/0001_create_notes.down.sql
DROP TABLE notes;
```

Migration IDs are local to the app, so the fully qualified identity is
`notes:0001_create_notes`. Register the migration in
`src/apps/notes/mod.rs`:

```rust,ignore
//! The notes application module.

mod models;
mod routes;

use crate::core::app::AppRegistration;
use crate::core::migrations::AppMigration;
use lahak::axum::{routing::get, Router};

const MIGRATIONS: &[AppMigration] = &[AppMigration::new(
    "0001_create_notes",
    "Create notes",
    &[],
    include_str!("migrations/0001_create_notes.up.sql"),
    Some(include_str!("migrations/0001_create_notes.down.sql")),
)];

/// Register the notes app and its routes.
pub fn register() -> AppRegistration {
    AppRegistration::new(
        "notes",
        "/notes",
        Router::new().route("/", get(routes::index)),
    )
    .with_migrations(MIGRATIONS)
}
```

Apply it and inspect the migration list:

```shell
cargo run -- migrate
cargo run -- show-migrations
```

## Add a model

Create `src/apps/notes/models.rs` with a plain row type and one query:

```rust,ignore
use lahak::sqlx::PgPool;

/// A note stored in the database.
#[derive(Debug, Clone)]
pub struct Note {
    /// Primary key.
    pub id: i64,
    /// Short title.
    pub title: String,
    /// Note body.
    pub body: String,
}

impl Note {
    /// Load every note, newest first.
    pub async fn all(pool: &PgPool) -> Result<Vec<Self>, lahak::sqlx::Error> {
        let rows: Vec<(i64, String, String)> = lahak::sqlx::query_as(
            "SELECT id, title, body FROM notes ORDER BY created_at DESC, id DESC",
        )
        .fetch_all(pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|(id, title, body)| Self { id, title, body })
            .collect())
    }
}
```

The `id`, `created_at`, and other columns are not magic. The query lists exactly
the columns the struct needs, while `ORDER BY` can use a column such as
`created_at` that the struct does not expose. If you prefer `sqlx`'s `FromRow`
derive, add `sqlx` as a direct dependency; its derive macro expects the `sqlx`
crate name.

## Query from the route

Replace `src/apps/notes/routes.rs` with a handler that extracts the shared
`AppState` and loads notes from its connection pool:

```rust,ignore
use lahak::askama::Template;
use lahak::axum::{extract::State, http::StatusCode};
use lahak::TemplateResponse;

use crate::core::extractors::TemplateMeta;
use crate::core::i18n;
use crate::core::i18n_args;
use crate::core::state::AppState;
use crate::core::urls;

use super::models::Note;

/// The notes index template.
#[derive(Template, TemplateResponse)]
#[template(path = "notes/templates/index.html", askama = lahak::askama)]
pub struct IndexTemplate {
    meta: TemplateMeta,
    notes: Vec<Note>,
}

/// Render the notes index page.
pub async fn index(
    State(state): State<AppState>,
    meta: TemplateMeta,
) -> Result<IndexTemplate, (StatusCode, String)> {
    let notes = Note::all(&state.db_pool).await.map_err(db_error)?;
    Ok(IndexTemplate { meta, notes })
}

fn db_error(error: lahak::sqlx::Error) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
}
```

The tutorial examples return the database error text for readability. A
production handler should log the error and return a generic message.

## Render the notes

Update `src/apps/notes/templates/index.html`:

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
{% endblock %}
```

The page is empty until there is at least one row. Insert one directly so the
next step has data to show:

```shell
psql -U postgres -d lahak -c \
  "INSERT INTO notes (title, body) VALUES ('First note', 'Hello from PostgreSQL');"
```

If you overrode `LAHAK_DATABASE__DATABASE_NAME`, use that database name in the
`psql` command instead.

Restart the server and refresh `/notes`. The row comes from the query in
`models.rs`.

Next: [add a form](04-forms.md) for creating notes from the browser.
