# Third-party notices

Qelvo is licensed under the Mozilla Public License 2.0 (see `LICENSE`). The
multiplayer implementation also benefits from the following projects.

## PCL-CE

The Rust implementation of the Terracotta/Scaffolding protocol, room-code
handling and Minecraft LAN discovery is derived from PCL-CE.

- Project: https://github.com/PCL-Community/PCL-CE
- License: Apache License 2.0 (see `LICENSES/Apache-2.0.txt`)
- Copyright: PCL Community and PCL-CE contributors

Portions of `app/rust/src/core/terracotta/` are a Rust port of PCL-CE's
`PCL.Core/Link/Scaffolding` and related code. Those ported files remain
available under the Apache License 2.0. The original Qelvo code is distributed
under the Mozilla Public License 2.0. Changes were made for the Rust
implementation.

## EasyTier

Qelvo downloads an unmodified official EasyTier release at runtime and runs it
as a separate process. EasyTier is not linked into Qelvo.

- Project: https://github.com/EasyTier/EasyTier
- License: GNU Lesser General Public License v3.0
- Copyright: EasyTier contributors

Users who redistribute Qelvo together with an EasyTier binary should keep the
LGPL notices and provide the corresponding source or a written offer as
required by the LGPL. Qelvo itself does not bundle EasyTier.

## Terracotta / Scaffolding-MC

The room-code format and the Scaffolding wire protocol are documented by the
Terracotta and Scaffolding-MC projects.

- https://github.com/burningtnt/Terracotta
- https://github.com/Scaffolding-MC/Scaffolding-MC

Qelvo does not include or link code from Terracotta or Terracotta-lib. The
implementation is based on the public protocol documentation and the
Apache-2.0 PCL-CE code noted above.
