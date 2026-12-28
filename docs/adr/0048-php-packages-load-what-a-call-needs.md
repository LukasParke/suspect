# PHP packages load what a call needs

PHP compiles a whole file when a program first uses anything in it, and it does so again for every process or request without an opcode cache. One `Codecs.php` for a large API therefore cost every call 180 MB, which is more than PHP's default limit of 128 MB. Each schema group, operation, body and block of validation nodes now has its own file, and Composer's classmap reads only the ones that a call uses (25 MB for the same call).

## Considered Options

- Ask users to raise `memory_limit` or enable the opcode cache: the first call would still fail with PHP's defaults, and command line programs run without that cache.
- One file per schema or validation node: it would read even less, but an API like Plex's would become tens of thousands of files, which Composer has to unpack and scan.

## Consequences

- The codecs of a schema are on the class of its group, such as `PetCodecs`; there is no single `Codecs` class.
