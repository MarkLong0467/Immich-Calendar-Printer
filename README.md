# Kinfolio

**Turn your Immich photos and your family's birthdays into a printed wall calendar.**

Kinfolio is a small self-hosted web app for homelabs that already run [Immich](https://immich.app). It remembers everyone's key dates, lets each of you pick photos from your own Immich library, and builds a PDF that's ready to send to a printer. Next year, copy the calendar and choose new photos. The dates and ages are already there.

![Three wall calendars made with Kinfolio: a lighthouse cover, October and April](docs/screenshots/hero.webp)

> [!NOTE]
> **This is a fork of [Rexeh/kinfolio](https://github.com/Rexeh/kinfolio)** that adds signing in with a read-only Immich API key (alongside email and password), US federal holidays, and a Sunday week start for US calendars. The ready-made image in the install steps below is the original, without these changes. To run this version, clone this repository and replace the `image:` line in `docker-compose.yml` with `build: .`, then run `docker compose up -d --build`. Compiling takes a while and needs a few GB of free memory.

- **Every birthday, once.** Add a date one time and it's on every calendar, with the age worked out for that year.
- **Your own photos.** Browse Immich by month, album or person, or describe what you're after.
- **Made for paper.** A5, A4 or A3, with print margins, bleed and a check for photos that would print blurry.
- **Tiny.** One 21 MB container that idles at about 5 MB of memory. [See the numbers](#a-small-footprint).

> [!IMPORTANT]
> **Kinfolio is built for your home network, not the public internet.** You sign in with your Immich email and password, or an Immich API key, so don't forward a port to it. To use it away from home, go through a VPN such as WireGuard or Tailscale. See [Security](#security).

## A look around

### 1. Add your key dates

Birthdays, anniversaries, things that happen every year and one-offs. Give each person a colour, and change the wording for a single year if it's a big one ("Jean's 80th party"). You can import dates from a CSV or JSON file, and export them again.

US federal holidays are filled in by default (New Year's Day through Christmas, with Juneteenth from 2021), along with days such as Mother's Day, Father's Day and daylight saving changes. Each holiday is printed on its real date. You can switch to UK bank holidays for England and Wales, Scotland or Northern Ireland in Settings, and turn either set off. New calendars start the week on Sunday for the US and on Monday for the UK.

![The Key dates page, with birthdays grouped by month](docs/screenshots/dates.webp)

### 2. Pick photos from Immich

Click a month and choose a photo. Kinfolio starts with what you took that month last year. You can also filter by album or person, search for "beach at sunset", or upload a picture that isn't in Immich.

Everyone in the house signs in as themselves and picks from their own library, on the same shared calendar.

![Choosing a photo for July from an Immich library](docs/screenshots/picker.webp)

### 3. Make it yours

The page sits in the middle and updates as you work.

- **13 photo layouts**, from one big picture to a grid of six.
- **Drag and zoom** each photo in its frame, with a warning before it gets too blurry to print.
- **Headings** above the dates or on the photos, in three styles of lettering.
- **Backgrounds** that change with the season, or one of 11 patterns. Or upload your own design, and choose whether it fills the page, stretches to fit or shows in full.
- **Change your mind** about a photo: undo is one click, and everything else saves as you go.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/editor-dark.webp">
  <img alt="The calendar editor: months on the left, the page in the middle, options on the right" src="docs/screenshots/editor.webp">
</picture>

It works on a phone too, so someone can choose their months from the sofa.

![Kinfolio on a phone, in light and dark mode](docs/screenshots/phone.webp)

### 4. Choose how it hangs

**One page a month** puts the photos above the dates on a single portrait sheet.

![Ten pages from a one-page-a-month calendar](docs/screenshots/year.webp)

**Two pages a month** gives the photo a page to itself above the binding, with the dates below. It comes in portrait or landscape.

![September and August as landscape calendars with two pages a month](docs/screenshots/landscape.webp)

### 5. Check it and print it

**Check and print** shows every page side by side. It lists empty frames and photos that may print blurry, gives you the year's dates to read through, and tells you what to ask the printer for. Then it makes the PDF.

![The Check and print page, with the finished PDF ready to download](docs/screenshots/print.webp)

Send the PDF to any printer that accepts your own artwork, and ask for wire binding. **Order one copy first** and read the dates on paper before you order the rest.

## Install

You need:

- **Immich v3**, with password sign-in turned on. Versions before 2.5 are refused.
- **Docker** on an x86-64 machine. There's no ARM image yet, so no Raspberry Pi.

1. Save this as `docker-compose.yml`:

   ```yaml
   services:
     kinfolio:
       image: ghcr.io/rexeh/kinfolio:latest
       container_name: kinfolio
       restart: unless-stopped
       ports:
         - "8095:8080"
       environment:
         TZ: Europe/London
       volumes:
         - kinfolio-data:/data
       networks:
         - immich
       mem_limit: 1g   # a ceiling for big PDFs; it idles at about 5 MB

   volumes:
     kinfolio-data:

   networks:
     immich:
       external: true
       name: immich_default   # check yours with: docker network ls
   ```

2. Start it and read the one-time setup code from the log:

   ```sh
   docker compose up -d
   docker logs kinfolio
   ```

3. Open `http://your-server:8095`. Enter the code and your Immich address, which is usually `http://immich_server:2283` when both run on the same Docker host.

4. Sign in, then press **New calendar**. You can use your Immich email and password, **or** paste a read-only Immich API key (Account Settings → API Keys) with these permissions: `user.read`, `album.read`, `asset.read`, `asset.view`, `asset.download` and `person.read`. With a key, Kinfolio never sees your password.

If Immich runs on another machine, leave out both `networks` sections and use the address you open Immich with.

### Settings

None of these are required.

| Variable | What it does |
|---|---|
| `TZ` | Your time zone. The default is `Europe/London`. |
| `ALLOWED_IMMICH_USERS` | The email addresses that may sign in, separated by commas. Leave it out to allow anyone with an account on your Immich. |
| `APP_BASE_URL` | The address you open Kinfolio with. Set it if you use HTTPS: an `https://` address makes the sign-in cookie HTTPS-only. |
| `IMMICH_URL` | Fills in the Immich address on the setup screen. |
| `AUTH_MODE` | How people sign in: `both` (the default: an Immich account **or** a pasted API key), `immich` (email and password only) or `apikey` (API key only). |
| `SECRET_KEY_FILE` | A file holding the secret that encrypts the stored Immich keys. If you leave it out, Kinfolio makes one in `/data`. |
| `THUMB_CACHE_MB` | The size limit for the thumbnail cache. The default is `2048`. |

[docker-compose.example.yml](docker-compose.example.yml) shows most of these, with the secret kept outside the data folder. If you use a folder such as `./data` instead of a named volume, run `sudo chown 65532:65532 data` first, because the container doesn't run as root.

### Updates and backups

```sh
docker compose pull && docker compose up -d
```

Everything is in `/data`: the database, uploads, finished PDFs and the secret key. Include that volume in your usual backups. Kinfolio also keeps 14 daily copies of its database in `/data/backups`, and makes another before any update that changes it.

## A small footprint

Kinfolio is something you open for a few evenings a year, so it shouldn't cost you anything the rest of the time.

| | Measured |
|---|---|
| Download | 21 MB |
| Memory when idle | about 5 MB |
| Processor when idle | 0% |
| Memory while making an A4 PDF | about 270 MB, for 4 seconds |
| Memory for the biggest job tested: A3, two pages a month | about 530 MB, for 6 seconds |

It's a single program in a bare container: no separate database, no Redis, no headless browser, no shell. It also runs as a non-root user.

<sub>Measured in December 2026 on a desktop PC, with 29 high-resolution photos, 3 mm bleed and Immich on the same machine. Your times will depend on your server. Larger originals can use more memory, which is why the example allows 1 GB.</sub>

## Security

Kinfolio is meant for a household that trusts each other, on a network you control.

**What it does with Immich**

- Your password is used once, to sign in to Immich and create an API key named "Kinfolio". The password isn't stored.
- The key can only read photos, albums and people. It can't change or delete anything. It's encrypted before it's saved.
- Creating and removing that key is the only change Kinfolio ever makes in Immich.
- Your browser never talks to Immich and never sees the key.

**What to know before you share it**

- Everyone who signs in can see and change every calendar and key date. Photos placed on a calendar are visible to all of them.
- Over plain `http://`, your Immich password crosses your network unencrypted. Put Kinfolio behind your reverse proxy with HTTPS if you can, and set `APP_BASE_URL`.
- It hasn't had an independent security review. That's one more reason to keep it off the public internet.

To cut the link, use **Settings → Disconnect from Immich**, or delete the "Kinfolio" key in Immich.

## Good to know

- Holidays are the United States and the UK only, and the app is in English. Paper sizes are still A5, A4 and A3: US Letter and Tabloid aren't added yet.
- There's no calendar feed (iCal) and there are no reminder emails. This makes a calendar for the wall.
- Photos are printed from the originals. For HEIC and RAW files, Kinfolio uses Immich's full-size JPEG, so turn on full-size images in Immich's settings if you have those.

## Development

The server is Rust (Axum, SQLite and [Typst](https://typst.app) for the pages) and the front end is SvelteKit. Both end up in a single binary. There's a fake Immich to develop against, so you don't need a real one:

```sh
cd web && npm ci && npm run build && cd ..
pip install pillow && python3 tools/mock-immich/mock_immich.py 2399 &
cd server && DATA_DIR=./data PORT=8080 cargo run    # prints the setup code
```

Open <http://localhost:8080>, use `http://127.0.0.1:2399` as the Immich address, and sign in as `test@example.com` with the password `test`. For front-end work, `npm run dev` in `web/` passes API calls to port 8080. Run `cargo test` in `server/` and `npm run check` in `web/` before you send a change.

## Credits

The fonts are DM Serif Display, Figtree and Great Vibes, under the [SIL Open Font License](server/assets/fonts). The family in the screenshots is made up, and the [photos](docs/screenshots/CREDITS.md) are in the public domain.

Kinfolio is an independent project and isn't affiliated with Immich.

## Licence

[WTFPL](LICENSE): do what you like with it. It comes without any warranty, to the extent the law allows. The fonts keep their own licence, linked above.
