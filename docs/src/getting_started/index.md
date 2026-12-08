# Getting Started

This tutorial builds a small notes application with Lahak. You start from the
bundled website scaffold and finish with:

- a page that lists notes stored in PostgreSQL;
- a validated, CSRF-protected form for adding notes;
- an admin module for creating, editing, and deleting notes.

Each chapter builds on the previous one and includes the complete code for the
files it changes.

## Before you begin

You need:

- Rust 1.94.0 or newer;
- a running PostgreSQL server;
- [Cargo Generate](https://cargo-generate.github.io/cargo-generate/).

The examples use Lahak's default database connection: PostgreSQL on
`localhost:5432`, user `postgres`, no password, and a database named `lahak`.
[Configuration](../configuration.md) explains how to change those values with a
TOML file or `LAHAK_DATABASE__*` environment variables.

## Chapters

1. [Create a site](01-create-a-site.md) — generate the project, apply
   migrations, and run it.
2. [Add an app](02-add-an-app.md) — create the `notes` app and mount its first
   page.
3. [Store data](03-database.md) — add a migration and query notes with SQL.
4. [Add a form](04-forms.md) — validate input and write notes from the browser.
5. [Use the admin](05-admin.md) — manage notes through Lahak's admin site.
6. [Next steps](06-next-steps.md) — where to go after the tutorial.

If you prefer to skip ahead, the reference chapters such as
[App registration](../app_registration.md), [Forms](../forms.md), and
[Admin](../admin.md) document the same APIs in more depth.
