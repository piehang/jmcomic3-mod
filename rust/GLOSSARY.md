# Glossary — JMComic3-RS (天堂)

| Original Term (JMComic3 JS) | Meaning | Rust Name (`jm-core`) |
|---|---|---|
| `REACT_APP_HOST` / `newsvr-2025.txt` | Encrypted API server list hosted on BytePlus TOS | `host::HOST_DISCOVERY_URLS` |
| `REACT_APP_HOST_BACKUP_CODE` | Embedded AES-256-ECB encrypted fallback server list | `host::HOST_BACKUP_CIPHERTEXT` |
| `jm3_Server` / `Server` | API domain list & line names (`线路1..4`) | `host::HostRoute` / `host::HostConfig` |
| `Tokenparam` / `Token` | Per-request timestamp+version and MD5 signature headers | `crypto::AuthHeaders` / `crypto::build_auth_headers` |
| `185Hcomic3PAPP7R` / `18comicAPPContent` | Request signing & response AES-256-ECB decryption secrets | `crypto::TOKEN_SECRET`, `crypto::DECRYPT_SECRETS` |
| `diosfjckwpqpdfjkvnqQjsik` | Host config AES-256-ECB key seed (`md5` hex) | `crypto::HOST_KEY_SEED` |
| `scramble_id` | Album/chapter ID threshold above which chapter images are sliced | `scramble::DEFAULT_SCRAMBLE_ID` / `ChapterData::scramble_id` |
| `x(img, aid, scrambleId, page)` | Image slice count & vertical strip reassembly routine | `scramble::slice_count`, `scramble::unscramble_image` |
| `API_APP_SETTING` (`setting`) | App settings including `img_host`, `app_shunts`, `scramble_id` | `client::JmClient::get_setting` |
| `API_COMIC_PROMOTE` (`promote`) | Home page curated sections | `client::JmClient::get_promote` |
| `API_COMIC_LATEST` (`latest`) | Latest updated comics feed | `client::JmClient::get_latest` |
| `API_CATEGORIES_FILTER_LIST` (`categories/filter`) | Filtered & ranked comic listing | `client::JmClient::get_category_filter` |
| `API_WEEK` / `week/filter` | Weekly Must-Read ("每周必看") editions and items | `client::JmClient::get_week`, `get_week_filter` |
| `API_COMIC_DETAIL` (`album`) | Comic album metadata, tags, chapters, related works | `client::JmClient::get_album` |
| `API_COMIC_READ` (`comic_read`) / `chapter` | Chapter image list and reading metadata | `client::JmClient::get_chapter` |
| `API_FORUM_LIST` / `comment` | Comments list, posting, voting, deletion | `client::JmClient::get_comments`, `post_comment`, `vote_comment`, `delete_comment` |
| `API_FAVORITE_LIST` / `favorite_folder` | Account favorites & folder CRUD | `client::JmClient::get_favorites`, `toggle_favorite`, `manage_favorite_folder` |
| `API_HISTORY_LIST` (`watch_list`) | Cloud reading history | `client::JmClient::get_watch_list`, `update_watch_list` |
| `AVS` / `jwttoken` | Session cookie & Bearer token returned by `login` | `client::SessionAuth` |
