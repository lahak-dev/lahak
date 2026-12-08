# Deployment examples

These files are starting points. Adjust the paths, user, host names, and
certificate locations for your environment.

- `nginx/lahak.conf.example` — static landing page and mdBook docs site for
  lahak.dev. The certificate has to be issued before this file is enabled;
  see [`website/README.md`](../website/README.md) for the full runbook.
- `nginx/lahak-app.conf.example` — reverse proxy for a Lahak application.
- `systemd/lahak.service.example` — systemd unit for a Lahak application.
- `systemd/lahak.env.example` — environment file with production secrets.

See [`docs/src/deploying.md`](../docs/src/deploying.md) for the full deployment
guide.
