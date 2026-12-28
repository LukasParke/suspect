//! Loads a generated PHP package without Composer.
//!
//! The package relies on Composer's classmap: a class comes from whichever
//! file under `src/` declares it, and a file is read when one of its classes
//! is first used. This writes a loader with the same two properties, so tests
//! that need no dependencies can run without a Composer install.

use std::path::Path;

const AUTOLOAD: &str = r#"<?php
declare(strict_types=1);
(static function (): void {
    $map = [];
    $files = new RecursiveIteratorIterator(new RecursiveDirectoryIterator(__DIR__ . '/src', FilesystemIterator::SKIP_DOTS));
    foreach ($files as $file) {
        $namespace = ''; $previous = null; $tokens = [];
        foreach (PhpToken::tokenize((string) file_get_contents($file->getPathname())) as $token) {
            if (!$token->isIgnorable()) { $tokens[] = $token; }
        }
        foreach ($tokens as $index => $token) {
            if ($token->is(T_NAMESPACE)) { $namespace = $tokens[$index + 1]->text; }
            elseif ($token->is([T_CLASS, T_INTERFACE, T_TRAIT, T_ENUM]) && !$previous?->is([T_DOUBLE_COLON, T_NEW]) && $tokens[$index + 1]->is(T_STRING)) {
                $map[strtolower($namespace . '\\' . $tokens[$index + 1]->text)] = $file->getPathname();
            }
            $previous = $token;
        }
    }
    spl_autoload_register(static function (string $class) use ($map): void {
        if (isset($map[strtolower($class)])) { require_once $map[strtolower($class)]; }
    });
})();
"#;

/// Writes `autoload.php` into a generated package (the `php` directory).
pub fn write(package: &Path) {
    std::fs::write(package.join("autoload.php"), AUTOLOAD).unwrap();
}
