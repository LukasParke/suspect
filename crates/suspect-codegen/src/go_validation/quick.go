// A quick yes-or-no check, to accept a value that matches its schema.
//
// The full engine keeps findings, paths, evaluated locations and exact budgets
// for each step. Most values match, and then nobody reads any of that. So a
// schema first becomes plain functions that only answer whether a value matches.
// Check takes "yes" from here. For any other answer it runs the full engine from
// the start, so findings, messages and failures always come from there.
//
// The visits counted here are fewer than the steps of the full engine. A package
// that was generated with a small budget wants those steps counted, so it always
// uses the full engine.
package sdk

import (
	"strconv"
	"sync/atomic"
	"unicode/utf8"
)

type quickAnswer int8

const (
	quickNo quickAnswer = iota
	quickYes
	// quickUnknown: only the full engine can tell. The schema needs evaluated
	// locations or a dynamic scope, or a budget ran out.
	quickUnknown
)

type quickTest func(s *validationSession, value Value, depth int) quickAnswer

// A schema is compiled when a value first reaches it. Two goroutines can compile
// the same schema; both functions give the same answers.
var quickTests = make([]atomic.Pointer[quickTest], len(checkedValidation.Nodes))

// With a smaller budget than this, each step and each digit counts.
var quickAmple = min(checkedValidation.Limits.MaxEvaluationSteps, checkedValidation.Limits.MaxEqualitySteps) >= 1<<20 &&
	checkedValidation.Limits.MaxNumberBytes >= 300

func quickly(answer bool) quickAnswer {
	if answer {
		return quickYes
	}
	return quickNo
}

// decide leaves the budgets as they were unless the value matches, because the
// full engine follows any other answer.
func (s *validationSession) decide(root int, value Value) quickAnswer {
	if !quickAmple || s.program != checkedValidation {
		return quickUnknown
	}
	steps, equality, numeric := s.steps, s.equality, s.numeric
	answer := s.quick(root, value, 0)
	if answer != quickYes {
		s.steps, s.equality, s.numeric = steps, equality, numeric
	}
	return answer
}

func (s *validationSession) quick(index int, value Value, depth int) quickAnswer {
	if depth >= s.program.Limits.MaxDepth || index < 0 || index >= len(quickTests) {
		return quickUnknown
	}
	switch value := value.(type) {
	case string:
		if !utf8.ValidString(value) {
			return quickUnknown
		}
	case nil, bool, Number, Integer, []Value, map[string]Value:
	default:
		return quickUnknown
	}
	test := quickTests[index].Load()
	if test == nil {
		compiled := quickNode(s.program.Nodes[index].Checks)
		test = &compiled
		quickTests[index].Store(test)
	}
	return (*test)(s, value, depth)
}

// quickSpend counts the visits that can multiply when a schema tests one value
// many times, so the total work stays within the session's budget.
func (s *validationSession) quickSpend(amount int) bool {
	s.steps -= amount
	return s.steps >= 0
}

func quickNode(checks []validationCheck) quickTest {
	tests := make([]quickTest, 0, len(checks))
	// A type test is cheap and rejects most wrong branches, so it goes first.
	for index := range checks {
		if checks[index].Op == "type" {
			tests = append(tests, quickCheck(&checks[index], checks))
		}
	}
	for index := range checks {
		if checks[index].Op != "type" {
			tests = append(tests, quickCheck(&checks[index], checks))
		}
	}
	if len(tests) == 1 {
		return tests[0]
	}
	return func(s *validationSession, value Value, depth int) quickAnswer {
		for _, test := range tests {
			if answer := test(s, value, depth); answer != quickYes {
				return answer
			}
		}
		return quickYes
	}
}

// quickWhole reads a number in plain integer notation that fits an int64.
func quickWhole(value Value) (int64, bool) {
	token := ""
	switch number := value.(type) {
	case Number:
		token = number.token
	case Integer:
		token = number.token
	case string:
		token = number
	default:
		return 0, false
	}
	whole, err := strconv.ParseInt(token, 10, 64)
	return whole, err == nil
}

func quickCheck(check *validationCheck, checks []validationCheck) quickTest {
	// The rules of the full engine for one value, without its nested schemas.
	full := func(s *validationSession, value Value, _ int) quickAnswer {
		err := s.instruction(*check, value, "", 0)
		if err == nil {
			return quickYes
		}
		if failure, ok := err.(*ValidationError); ok && failure.Kind == "invalid" {
			return quickNo
		}
		return quickUnknown
	}
	switch check.Op {
	case "always":
		return func(*validationSession, Value, int) quickAnswer { return quickly(check.truth) }
	case "type":
		return quickType(check, full)
	case "const":
		return quickLiterals([]Value{check.constant}, full)
	case "enum":
		return quickLiterals(check.literals, full)
	case "multipleOf", "uniqueItems":
		return full
	case "bound":
		limit, plain := quickWhole(check.operand)
		return func(s *validationSession, value Value, depth int) quickAnswer {
			switch value.(type) {
			case Number, Integer:
			default:
				return quickYes
			}
			number, whole := quickWhole(value)
			if !plain || !whole {
				return full(s, value, depth)
			}
			if number == limit {
				return quickly(!check.Exclusive)
			}
			return quickly((number < limit) == check.maximum)
		}
	case "count":
		limit, plain := quickWhole(check.operand)
		return func(s *validationSession, value Value, depth int) quickAnswer {
			if !plain {
				return full(s, value, depth)
			}
			size := 0
			switch value := value.(type) {
			case string:
				if check.countTarget != "string" {
					return quickYes
				}
				size = utf8.RuneCountInString(value)
			case []Value:
				if check.countTarget != "array" {
					return quickYes
				}
				size = len(value)
			case map[string]Value:
				if check.countTarget != "object" {
					return quickYes
				}
				size = len(value)
			default:
				return quickYes
			}
			if check.maximum {
				return quickly(int64(size) <= limit)
			}
			return quickly(int64(size) >= limit)
		}
	case "pattern":
		return func(s *validationSession, value Value, _ int) quickAnswer {
			text, ok := value.(string)
			if !ok {
				return quickYes
			}
			return s.quickPattern(&check.Program, text)
		}
	case "required":
		return func(_ *validationSession, value Value, _ int) quickAnswer {
			if object, ok := value.(map[string]Value); ok {
				for _, name := range check.Names {
					if _, exists := object[name]; !exists {
						return quickNo
					}
				}
			}
			return quickYes
		}
	case "dependentRequired":
		return func(_ *validationSession, value Value, _ int) quickAnswer {
			if object, ok := value.(map[string]Value); ok {
				for _, dependency := range check.requiredDependencies {
					if _, exists := object[dependency.name]; !exists {
						continue
					}
					for _, name := range dependency.required {
						if _, exists := object[name]; !exists {
							return quickNo
						}
					}
				}
			}
			return quickYes
		}
	case "properties", "additionalProperties", "additionalPropertiesWithPatterns", "patternProperties", "propertyNames", "dependentSchemas":
		return quickObject(check, checks)
	case "items", "prefixItems", "contains":
		return quickArray(check)
	case "ref":
		return func(s *validationSession, value Value, depth int) quickAnswer {
			return s.quick(check.target, value, depth+1)
		}
	case "allOf", "anyOf", "oneOf", "not", "if":
		return quickBranches(check)
	}
	return func(*validationSession, Value, int) quickAnswer { return quickUnknown }
}

func quickType(check *validationCheck, full quickTest) quickTest {
	var null, boolean, text, array, object, number, integer bool
	for _, name := range check.Types {
		switch name {
		case "null":
			null = true
		case "boolean":
			boolean = true
		case "string":
			text = true
		case "array":
			array = true
		case "object":
			object = true
		case "number":
			number = true
		case "integer":
			integer = true
		}
	}
	return func(s *validationSession, value Value, depth int) quickAnswer {
		switch value.(type) {
		case nil:
			return quickly(null)
		case bool:
			return quickly(boolean)
		case string:
			return quickly(text)
		case []Value:
			return quickly(array)
		case map[string]Value:
			return quickly(object)
		case Number, Integer:
			if number || !integer {
				return quickly(number)
			}
			if _, whole := quickWhole(value); whole {
				return quickYes
			}
			return full(s, value, depth)
		}
		return quickUnknown
	}
}

func quickLiterals(literals []Value, full quickTest) quickTest {
	texts, others := map[string]bool{}, false
	for _, literal := range literals {
		if text, ok := literal.(string); ok {
			texts[text] = true
		} else {
			others = true
		}
	}
	return func(s *validationSession, value Value, depth int) quickAnswer {
		if text, ok := value.(string); ok {
			return quickly(texts[text])
		}
		if !others {
			return quickNo
		}
		return full(s, value, depth)
	}
}

func (s *validationSession) quickPattern(program *validationPattern, text string) quickAnswer {
	matched, err := validationScopedPattern(program, text, func() error {
		return s.spend(ValidationSource{}, "", 1)
	})
	if err != nil {
		return quickUnknown
	}
	return quickly(matched)
}

func quickObject(check *validationCheck, checks []validationCheck) quickTest {
	targets := make(map[string]int, len(check.Properties))
	for _, property := range check.Properties {
		targets[property.Name] = property.Target
	}
	declared := make(map[string]bool, len(check.Declared))
	for _, name := range check.Declared {
		declared[name] = true
	}
	patterns := check.patterns
	if check.Op == "additionalPropertiesWithPatterns" {
		for index := range checks {
			if checks[index].Op == "patternProperties" {
				patterns = checks[index].patterns
			}
		}
	}
	var member func(s *validationSession, name string, item Value, depth int) quickAnswer
	switch check.Op {
	case "properties":
		member = func(s *validationSession, name string, item Value, depth int) quickAnswer {
			if target, ok := targets[name]; ok {
				return s.quick(target, item, depth)
			}
			return quickYes
		}
	case "additionalProperties", "additionalPropertiesWithPatterns":
		member = func(s *validationSession, name string, item Value, depth int) quickAnswer {
			if declared[name] {
				return quickYes
			}
			for index := range patterns {
				if answer := s.quickPattern(&patterns[index].program, name); answer != quickNo {
					return answer
				}
			}
			return s.quick(check.target, item, depth)
		}
	case "patternProperties":
		member = func(s *validationSession, name string, item Value, depth int) quickAnswer {
			for index := range patterns {
				answer := s.quickPattern(&patterns[index].program, name)
				if answer == quickYes {
					answer = s.quick(patterns[index].target, item, depth)
				} else if answer == quickNo {
					continue
				}
				if answer != quickYes {
					return answer
				}
			}
			return quickYes
		}
	case "propertyNames":
		member = func(s *validationSession, name string, _ Value, depth int) quickAnswer {
			return s.quick(check.target, name, depth)
		}
	case "dependentSchemas":
		return func(s *validationSession, value Value, depth int) quickAnswer {
			object, ok := value.(map[string]Value)
			if !ok {
				return quickYes
			}
			if !s.quickSpend(len(check.dependent) + 1) {
				return quickUnknown
			}
			for _, dependency := range check.dependent {
				if _, exists := object[dependency.Name]; !exists {
					continue
				}
				if answer := s.quick(dependency.Target, value, depth+1); answer != quickYes {
					return answer
				}
			}
			return quickYes
		}
	}
	return func(s *validationSession, value Value, depth int) quickAnswer {
		object, ok := value.(map[string]Value)
		if !ok {
			return quickYes
		}
		if !s.quickSpend(len(object) + 1) {
			return quickUnknown
		}
		for name, item := range object {
			if answer := member(s, name, item, depth+1); answer != quickYes {
				return answer
			}
		}
		return quickYes
	}
}

func quickArray(check *validationCheck) quickTest {
	if check.Op == "contains" {
		least, most, plain := int64(1), int64(0), true
		if check.Minimum != nil {
			least, plain = quickWhole(*check.Minimum)
		}
		if check.maximumCount != nil && plain {
			most, plain = quickWhole(*check.maximumCount)
		}
		return func(s *validationSession, value Value, depth int) quickAnswer {
			array, ok := value.([]Value)
			if !ok {
				return quickYes
			}
			if !plain || !s.quickSpend(len(array)+1) {
				return quickUnknown
			}
			count := int64(0)
			for _, item := range array {
				switch s.quick(check.target, item, depth+1) {
				case quickYes:
					count++
				case quickUnknown:
					return quickUnknown
				}
			}
			return quickly(count >= least && (check.maximumCount == nil || count <= most))
		}
	}
	return func(s *validationSession, value Value, depth int) quickAnswer {
		array, ok := value.([]Value)
		if !ok {
			return quickYes
		}
		if !s.quickSpend(len(array) + 1) {
			return quickUnknown
		}
		for index, item := range array {
			target := check.target
			if check.Op == "prefixItems" {
				if index >= len(check.Targets) {
					break
				}
				target = check.Targets[index]
			} else if index < check.Start {
				continue
			}
			if answer := s.quick(target, item, depth+1); answer != quickYes {
				return answer
			}
		}
		return quickYes
	}
}

func quickBranches(check *validationCheck) quickTest {
	return func(s *validationSession, value Value, depth int) quickAnswer {
		if !s.quickSpend(len(check.Targets) + 2) {
			return quickUnknown
		}
		switch check.Op {
		case "not":
			switch s.quick(check.target, value, depth+1) {
			case quickYes:
				return quickNo
			case quickNo:
				return quickYes
			}
			return quickUnknown
		case "if":
			target := check.ElseTarget
			switch s.quick(check.Condition, value, depth+1) {
			case quickYes:
				target = check.ThenTarget
			case quickUnknown:
				return quickUnknown
			}
			if target == nil {
				return quickYes
			}
			return s.quick(*target, value, depth+1)
		}
		matches := 0
		for _, target := range check.Targets {
			switch s.quick(target, value, depth+1) {
			case quickUnknown:
				return quickUnknown
			case quickYes:
				// The other branches still run: one that can't finish is a
				// failure, also when this one matches.
				matches++
				if check.Op == "oneOf" && matches > 1 {
					return quickNo
				}
			case quickNo:
				if check.Op == "allOf" {
					return quickNo
				}
			}
		}
		return quickly(matches != 0 || check.Op == "allOf")
	}
}
