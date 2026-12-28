<?php
declare(strict_types=1);
namespace __NAMESPACE__;

/** Only the full engine can answer for this schema or value. @internal */
final class ValidationUndecided extends \Exception {}

/**
 * A quick yes-or-no check, to accept a value that matches its schema.
 *
 * The full engine keeps findings, paths, evaluated locations and exact budgets for
 * each step. Most values match, and then nobody reads any of that. So each schema
 * is first turned into closures that only answer whether a value matches. A caller
 * takes "yes" from here. For any other answer it runs the full engine from the
 * start, so messages and failures always come from there.
 *
 * A schema is compiled when a value first reaches it. `ValidationUndecided`
 * means that only the full engine can answer: the schema needs evaluated locations
 * or a dynamic scope, or a budget ran out.
 *
 * The visits counted here are fewer than the steps of the full engine. A package
 * that was generated with a small budget wants those steps counted, so it always
 * uses the full engine.
 *
 * @phpstan-type Test \Closure(JsonValue, ValidationSession, int): bool
 * @internal
 */
final class QuickChecks
{
    /** @var array<int, Test> */
    private array $tests = [];

    /** With smaller budgets than these, each step and each digit counts. */
    public static function ample(int $steps, int $equalities, int $numberBytes): bool
    {
        return min($steps, $equalities) >= 1 << 20 && $numberBytes >= 300;
    }

    /** The checks of this package's own program, or null if its budgets are small. */
    public static function shipped(): ?self
    {
        /** @var self|null $checks */
        static $checks = null;
        if (!self::ample(RuntimeConfig::MAX_EVALUATION_STEPS, RuntimeConfig::MAX_EQUALITY_STEPS, RuntimeConfig::MAX_NUMBER_BYTES)) { return null; }
        return $checks ??= new self();
    }

    public function test(int $schema, JsonValue $value, ValidationSession $run, int $depth): bool
    {
        if ($depth >= RuntimeConfig::MAX_SCHEMA_DEPTH) { throw new ValidationUndecided(); }
        return ($this->tests[$schema] ??= $this->schema($schema))($value, $run, $depth);
    }

    /** @return Test */
    private function schema(int $index): \Closure
    {
        $node = ValidationProgram::node($index);
        if ($node === null) { throw new ValidationUndecided(); }
        $types = $others = [];
        foreach ($node->checks as $check) {
            // A type test is cheap and rejects most wrong branches, so it goes first.
            if ($check->op === 'type') { $types[] = $this->type($check); } else { $others[] = $this->check($check, $node); }
        }
        $tests = [...$types, ...$others];
        if (count($tests) === 1) { return $tests[0]; }
        return static function (JsonValue $value, ValidationSession $run, int $depth) use ($tests): bool {
            foreach ($tests as $test) { if (!$test($value, $run, $depth)) { return false; } }
            return true;
        };
    }

    /** @return Test */
    private function type(ValidationInstruction $check): \Closure
    {
        $kinds = [];
        foreach (JsonKind::cases() as $kind) { if (in_array($kind->value, $check->types, true)) { $kinds[] = $kind; } }
        if (in_array('integer', $check->types, true) && !in_array(JsonKind::Number, $kinds, true)) {
            return static fn (JsonValue $value, ValidationSession $run): bool => $value->kind === JsonKind::Number
                ? self::whole($value->asNumber()) !== null || $run->accepts($check, $value)
                : in_array($value->kind, $kinds, true);
        }
        if (count($kinds) === 1) {
            $only = $kinds[0];
            return static fn (JsonValue $value): bool => $value->kind === $only;
        }
        return static fn (JsonValue $value): bool => in_array($value->kind, $kinds, true);
    }

    /** The value of a short number in plain integer notation, or null for other numbers. */
    private static function whole(?JsonNumber $number): ?int
    {
        if ($number === null || strlen($number->token) > 18) { return null; }
        return ctype_digit($number->token[0] === '-' ? substr($number->token, 1) : $number->token) ? (int) $number->token : null;
    }

    /**
     * The strings in the operands, or null if the full engine has to read them.
     * @param list<ValidationLiteral> $literals
     * @return ?array<array-key, true>
     */
    private static function strings(array $literals): ?array
    {
        $strings = [];
        try {
            foreach ($literals as $literal) {
                $value = $literal->value(null);
                if ($value->kind === JsonKind::String) { $strings[$value->asString()] = true; }
            }
        } catch (JsonError) { return null; }
        return $strings;
    }

    /** @return Test */
    private function check(ValidationInstruction $check, ValidationNode $node): \Closure
    {
        $target = $check->target; $targets = $check->targets;
        switch ($check->op) {
            case 'always':
                return static fn (): bool => $check->truth;
            case 'const':
            case 'enum':
                $strings = self::strings($check->constant === null ? $check->literals : [$check->constant]);
                return static fn (JsonValue $value, ValidationSession $run): bool => $strings !== null && $value->kind === JsonKind::String
                    ? isset($strings[$value->asString()])
                    : $run->accepts($check, $value);
            case 'multipleOf':
            case 'uniqueItems':
            case 'pattern':
                return static fn (JsonValue $value, ValidationSession $run): bool => $run->accepts($check, $value);
            case 'bound':
                $limit = self::whole($check->number);
                return static function (JsonValue $value, ValidationSession $run) use ($check, $limit): bool {
                    if ($value->kind !== JsonKind::Number) { return true; }
                    $number = self::whole($value->asNumber());
                    if ($number === null || $limit === null) { return $run->accepts($check, $value); }
                    if ($number === $limit) { return !$check->exclusive; }
                    return $check->maximum ? $number < $limit : $number > $limit;
                };
            case 'count':
                $limit = self::whole($check->number);
                return static function (JsonValue $value, ValidationSession $run) use ($check, $limit): bool {
                    if ($value->kind->value !== $check->countTarget) { return true; }
                    if ($limit === null) { return $run->accepts($check, $value); }
                    $count = match ($value->kind) {
                        JsonKind::Array => count($value->asArray()), JsonKind::Object => count($value->asObject()),
                        default => ValidationSession::scalarCount($value->asString()),
                    };
                    return $check->maximum ? $count <= $limit : $count >= $limit;
                };
            case 'required':
                return static function (JsonValue $value) use ($check): bool {
                    if ($value->kind !== JsonKind::Object) { return true; }
                    $members = $value->asObject();
                    foreach ($check->names as $name) { if (!isset($members[$name])) { return false; } }
                    return true;
                };
            case 'dependentRequired':
                return static function (JsonValue $value) use ($check): bool {
                    if ($value->kind !== JsonKind::Object) { return true; }
                    $members = $value->asObject();
                    foreach ($check->requirements as [$trigger, $names]) {
                        if (!isset($members[$trigger])) { continue; }
                        foreach ($names as $name) { if (!isset($members[$name])) { return false; } }
                    }
                    return true;
                };
            case 'properties':
                $properties = array_column($check->properties, 1, 0);
                return function (JsonValue $value, ValidationSession $run, int $depth) use ($properties): bool {
                    if ($value->kind !== JsonKind::Object) { return true; }
                    $members = $value->asObject(); $run->visit(count($members) + 1);
                    foreach ($members as $name => $item) {
                        if (isset($properties[$name]) && !$this->test($properties[$name], $item, $run, $depth + 1)) { return false; }
                    }
                    return true;
                };
            case 'additionalProperties':
            case 'additionalPropertiesWithPatterns':
                $declared = array_fill_keys($check->declared, true); $patterns = [];
                if ($check->op === 'additionalPropertiesWithPatterns') {
                    foreach ($node->checks as $sibling) { if ($sibling->op === 'patternProperties') { $patterns = $sibling->patterns; } }
                }
                return function (JsonValue $value, ValidationSession $run, int $depth) use ($check, $declared, $target, $patterns): bool {
                    if ($value->kind !== JsonKind::Object) { return true; }
                    $members = $value->asObject(); $run->visit(count($members) + 1);
                    foreach ($members as $name => $item) {
                        if (isset($declared[$name])) { continue; }
                        foreach ($patterns as $pattern) { if ($run->pattern($pattern->program, (string) $name, $check, '')) { continue 2; } }
                        if (!$this->test($target, $item, $run, $depth + 1)) { return false; }
                    }
                    return true;
                };
            case 'patternProperties':
                return function (JsonValue $value, ValidationSession $run, int $depth) use ($check): bool {
                    if ($value->kind !== JsonKind::Object) { return true; }
                    $members = $value->asObject(); $run->visit(count($members) + 1);
                    foreach ($members as $name => $item) {
                        foreach ($check->patterns as $pattern) {
                            if ($run->pattern($pattern->program, (string) $name, $check, '') && !$this->test($pattern->target, $item, $run, $depth + 1)) { return false; }
                        }
                    }
                    return true;
                };
            case 'propertyNames':
                return function (JsonValue $value, ValidationSession $run, int $depth) use ($target): bool {
                    if ($value->kind !== JsonKind::Object) { return true; }
                    $members = $value->asObject(); $run->visit(count($members) + 1);
                    foreach ($members as $name => $_) {
                        if (!$this->test($target, JsonValue::fromString((string) $name), $run, $depth + 1)) { return false; }
                    }
                    return true;
                };
            case 'items':
            case 'prefixItems':
                $start = $check->op === 'items' ? $check->start : null;
                return function (JsonValue $value, ValidationSession $run, int $depth) use ($start, $target, $targets): bool {
                    if ($value->kind !== JsonKind::Array) { return true; }
                    $items = $value->asArray(); $run->visit(count($items) + 1);
                    foreach ($items as $index => $item) {
                        if ($start === null) {
                            if (!isset($targets[$index])) { break; }
                            $target = $targets[$index];
                        } elseif ($index < $start) { continue; }
                        if (!$this->test($target, $item, $run, $depth + 1)) { return false; }
                    }
                    return true;
                };
            case 'contains':
                $least = $check->containsMinimum === null ? 1 : self::whole($check->containsMinimum);
                $most = $check->containsMaximum === null ? PHP_INT_MAX : self::whole($check->containsMaximum);
                return function (JsonValue $value, ValidationSession $run, int $depth) use ($target, $least, $most): bool {
                    if ($value->kind !== JsonKind::Array) { return true; }
                    if ($least === null || $most === null) { throw new ValidationUndecided(); }
                    $items = $value->asArray(); $run->visit(count($items) + 1); $count = 0;
                    foreach ($items as $item) { if ($this->test($target, $item, $run, $depth + 1)) { ++$count; } }
                    return $count >= $least && $count <= $most;
                };
            case 'ref':
                return fn (JsonValue $value, ValidationSession $run, int $depth): bool => $this->test($target, $value, $run, $depth + 1);
            case 'allOf':
                return function (JsonValue $value, ValidationSession $run, int $depth) use ($targets): bool {
                    $run->visit(count($targets));
                    foreach ($targets as $target) { if (!$this->test($target, $value, $run, $depth + 1)) { return false; } }
                    return true;
                };
            case 'anyOf':
            case 'oneOf':
                $many = $check->op === 'anyOf';
                return function (JsonValue $value, ValidationSession $run, int $depth) use ($targets, $many): bool {
                    $run->visit(count($targets)); $matches = 0;
                    // The others still run after a match: a branch that can't
                    // finish is a failure, also when another one matches.
                    foreach ($targets as $target) { if ($this->test($target, $value, $run, $depth + 1)) { ++$matches; } }
                    return $many ? $matches > 0 : $matches === 1;
                };
            case 'not':
                return function (JsonValue $value, ValidationSession $run, int $depth) use ($target): bool {
                    $run->visit(1);
                    return !$this->test($target, $value, $run, $depth + 1);
                };
            case 'if':
                return function (JsonValue $value, ValidationSession $run, int $depth) use ($check): bool {
                    $run->visit(2);
                    $next = $this->test($check->condition, $value, $run, $depth + 1) ? $check->thenTarget : $check->elseTarget;
                    return $next === null || $this->test($next, $value, $run, $depth + 1);
                };
            case 'dependentSchemas':
                return function (JsonValue $value, ValidationSession $run, int $depth) use ($check): bool {
                    if ($value->kind !== JsonKind::Object) { return true; }
                    $members = $value->asObject(); $run->visit(count($check->dependencies) + 1);
                    foreach ($check->dependencies as [$trigger, $dependency]) {
                        if (isset($members[$trigger]) && !$this->test($dependency, $value, $run, $depth + 1)) { return false; }
                    }
                    return true;
                };
            default:
                return static fn (): bool => throw new ValidationUndecided();
        }
    }
}

/** How the session of the full engine uses the quick checks. @internal */
trait QuickValidation
{
    private ?QuickChecks $quick = null;

    /**
     * Whether the value matches, without a reason. Null means that only the full
     * engine can tell. Only a match uses up budget, because the full engine follows
     * any other answer.
     */
    private function decide(int $root, JsonValue $value): ?bool
    {
        if ($this->quick === null) { return null; }
        $steps = $this->steps; $equalities = $this->equalities; $numeric = $this->numeric; $answer = null;
        try { return $answer = $this->quick->test($root, $value, $this, 0); }
        catch (ValidationUndecided | ValidationError) { return null; }
        finally { if ($answer !== true) { $this->steps = $steps; $this->equalities = $equalities; $this->numeric = $numeric; } }
    }

    /**
     * A schema can test one value many times. This counts the visits that can
     * multiply, so the total work stays within the budget of this session.
     * @internal
     */
    public function visit(int $amount): void
    {
        $this->control?->check();
        $this->steps -= $amount;
        if ($this->steps < 0) { throw new ValidationUndecided(); }
    }

    /** The full engine's own step for a check that needs no other schema. @internal */
    public function accepts(ValidationInstruction $check, JsonValue $value): bool { return $this->instruction($check, $value, '', 0) === null; }
}
