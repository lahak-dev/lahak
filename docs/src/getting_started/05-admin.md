# Use the admin

Lahak's admin site renders registered CRUD modules with list, add, edit, delete,
and history pages. This chapter exposes the notes app in the admin and creates
the first superuser.

## Admin dependencies

Lahak re-exports `async_trait`, `serde`, and `serde_json`, so no extra
`Cargo.toml` dependencies are needed. Use `lahak::async_trait` for the admin
trait implementations and point the `serde` derive at Lahak's re-export with
`#[serde(crate = "lahak::serde")]`.

## Define the admin module

Create `src/apps/notes/admin.rs`:

```rust,ignore
use lahak::admin::admin::errors::AdminError;
use lahak::admin::admin::module::{AdminCrudModule, AdminForm, AdminSubmitResult};
use lahak::admin::{AdminMeta, ListPage, ListQuery};
use lahak::async_trait;
use lahak::axum::extract::Request;
use lahak::core::extractors::TemplateMeta;
use lahak::core::state::AppState;
use lahak::serde::Serialize;

use super::forms::NoteForm;

const NOTE_META: AdminMeta = AdminMeta::builder("note") // URL segment and permission prefix
    .verbose_name("Note") // singular label
    .verbose_name_plural("Notes") // plural label
    .group_title("Content") // group heading on the admin index
    .list_columns(&["title"]) // columns shown in the list
    .build();

/// Admin CRUD module for notes.
pub struct NoteAdmin;

#[derive(Debug, Serialize)]
#[serde(crate = "lahak::serde")]
struct NoteRow {
    id: String,
    title: String,
}

fn db_error(error: lahak::sqlx::Error) -> AdminError {
    match error {
        lahak::sqlx::Error::RowNotFound => AdminError::NotFound,
        other => AdminError::internal(other),
    }
}

fn note_id(id: &str) -> Result<i64, AdminError> {
    id.parse()
        .map_err(|_| AdminError::bad_request("invalid note id"))
}

#[async_trait]
impl AdminCrudModule for NoteAdmin {
    const META: &'static AdminMeta = &NOTE_META;
    type AddForm = NoteForm;
    type EditForm = NoteForm;

    async fn get_list(
        state: &AppState,
        query: &ListQuery,
        _request: &Request,
    ) -> Result<ListPage, AdminError> {
        let total: i64 = lahak::sqlx::query_scalar("SELECT COUNT(*) FROM notes")
            .fetch_one(&state.db_pool)
            .await
            .map_err(db_error)?;
        let total = usize::try_from(total).unwrap_or(usize::MAX);
        let offset = query.offset().min(total);
        if offset >= total {
            return Ok(ListPage::new(Vec::new(), total));
        }

        let rows: Vec<(String, String)> = lahak::sqlx::query_as(
            "SELECT id::text AS id, title FROM notes \
             ORDER BY created_at DESC, id DESC LIMIT $1 OFFSET $2",
        )
        .bind(query.per_page as i64)
        .bind(offset as i64)
        .fetch_all(&state.db_pool)
        .await
        .map_err(db_error)?;

        let rows = rows
            .into_iter()
            .map(|(id, title)| NoteRow { id, title })
            .map(|row| lahak::serde_json::to_value(row).expect("serialize note row"))
            .collect();

        Ok(ListPage::new(rows, total))
    }

    async fn get_add_form(_state: &AppState) -> Result<Option<Self::AddForm>, AdminError> {
        Ok(Some(NoteForm::default()))
    }

    async fn get_edit_form(
        state: &AppState,
        _meta: &TemplateMeta,
        id: &str,
    ) -> Result<Option<Self::EditForm>, AdminError> {
        let (title, body): (String, String) =
            lahak::sqlx::query_as("SELECT title, body FROM notes WHERE id = $1")
                .bind(note_id(id)?)
                .fetch_one(&state.db_pool)
                .await
                .map_err(db_error)?;

        Ok(Some(NoteForm {
            title,
            body,
            ..NoteForm::default()
        }))
    }

    async fn get_delete_item(state: &AppState, id: &str) -> Result<String, AdminError> {
        let title: String = lahak::sqlx::query_scalar("SELECT title FROM notes WHERE id = $1")
            .bind(note_id(id)?)
            .fetch_one(&state.db_pool)
            .await
            .map_err(db_error)?;

        Ok(title)
    }

    async fn delete(state: &AppState, id: &str) -> Result<String, AdminError> {
        let title: String =
            lahak::sqlx::query_scalar("DELETE FROM notes WHERE id = $1 RETURNING title")
                .bind(note_id(id)?)
                .fetch_one(&state.db_pool)
                .await
                .map_err(db_error)?;

        Ok(title)
    }
}

#[async_trait]
impl AdminForm for NoteForm {
    async fn submit(
        &self,
        state: &AppState,
        id: Option<&str>,
    ) -> Result<AdminSubmitResult, AdminError> {
        if let Some(id) = id {
            let (id, title): (i64, String) = lahak::sqlx::query_as(
                "UPDATE notes SET title = $1, body = $2 \
                 WHERE id = $3 RETURNING id, title",
            )
            .bind(self.title.trim())
            .bind(&self.body)
            .bind(note_id(id)?)
            .fetch_one(&state.db_pool)
            .await
            .map_err(db_error)?;

            Ok(AdminSubmitResult::updated(id.to_string(), title))
        } else {
            let (id, title): (i64, String) = lahak::sqlx::query_as(
                "INSERT INTO notes (title, body) VALUES ($1, $2) \
                 RETURNING id, title",
            )
            .bind(self.title.trim())
            .bind(&self.body)
            .fetch_one(&state.db_pool)
            .await
            .map_err(db_error)?;

            Ok(AdminSubmitResult::created(id.to_string(), title))
        }
    }
}
```

`AdminCrudModule` supplies the standard admin routes. `AdminForm::submit`
persists the same `NoteForm` used by the public page, inserting when `id` is
`None` and updating otherwise.

## Register the admin module

Update `src/apps/notes/mod.rs` to register the module and its model
permissions:

```rust,ignore
//! The notes application module.

#[cfg(feature = "admin")]
mod admin;
mod forms;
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
    let registration = AppRegistration::new(
        "notes",
        "/notes",
        Router::new().route("/", get(routes::index).post(routes::create)),
    )
    .with_migrations(MIGRATIONS);

    #[cfg(feature = "admin")]
    let registration = registration
        .with_admin_module(lahak::admin::crud::<admin::NoteAdmin>())
        .with_model_permissions(["note"]);

    registration
}
```

The `#[cfg(feature = "admin")]` guard keeps the site building when it is built
with `--no-default-features`, which disables the admin.

`with_model_permissions(["note"])` contributes `note_add`, `note_change`,
`note_delete`, and `note_view`. Lahak inserts any missing permissions when the
server starts.

## Create the initial superuser

The admin requires a user with the `is_admin` or `is_superuser` flag. Create a
superuser with the auth app's `create-user` command:

```shell
cargo run -- create-user \
  --username admin \
  --email admin@example.com \
  --superuser
```

The command prompts for the password twice. `--superuser` also grants admin
access, so this account can sign in immediately. Run it after the auth
migrations have been applied; Chapter 1 does that with `cargo run -- migrate`.

## Use the admin

Start the server:

```shell
cargo run -- run-server
```

Open <http://127.0.0.1:8000/admin> and sign in as `admin`. The notes module
appears under **Content**. From there you can:

- list notes;
- add a note;
- edit a note;
- delete a note and confirm the deletion;
- open a note's operation history.

The admin labels (`Note`, `Notes`, `Content`, and the `title` column) are Fluent
message IDs. Without translations they fall back to those identifiers; see
[Internationalization](../i18n.md) when you want translated admin labels.

Non-superuser administrators need the `note_*` permissions. Assign them through
the built-in user and group admin, or grant them programmatically. See
[Admin](../admin.md#access-and-permissions) for the permission model.

Next: [next steps](06-next-steps.md).
