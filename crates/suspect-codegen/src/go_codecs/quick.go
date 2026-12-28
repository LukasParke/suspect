package sdk

import (
	"reflect"
	"strconv"
	"sync"
)

// The quick conversion of a document that matches its schema. It keeps no paths
// and gives no reasons. When a value isn't as expected it gives up, and the full
// conversion starts again.

// codecLayout is one object model, prepared for reading.
type codecLayout struct {
	fields   map[string]codecSlot
	required []string
	extras   *codecType
}
type codecSlot struct {
	index []int
	ty    *codecType
}

var codecLayouts sync.Map // model name to *codecLayout

type codecReader struct {
	context *codecContext
}

func codecReadQuickly(name string, value Value, target reflect.Value) bool {
	// A small budget asks for the full conversion, which counts each step.
	if codecPlan.MaxSteps < 1<<20 {
		return false
	}
	reader := codecReader{newCodecContext(name)}
	return reader.context.validation.decide(codecPlan.Models[name].Root, value) == quickYes && reader.model(name, target, value, 0)
}

func codecLayoutOf(name string, native reflect.Type) *codecLayout {
	if known, ok := codecLayouts.Load(name); ok {
		return known.(*codecLayout)
	}
	model := codecPlan.Models[name]
	layout := &codecLayout{fields: make(map[string]codecSlot, len(model.Fields)), extras: model.Extras}
	for index := range model.Fields {
		field := &model.Fields[index]
		place, _ := native.FieldByName(field.Name)
		layout.fields[field.Wire] = codecSlot{place.Index, &field.Type}
		if field.Required {
			layout.required = append(layout.required, field.Wire)
		}
	}
	codecLayouts.Store(name, layout)
	return layout
}

func (r codecReader) model(name string, target reflect.Value, value Value, depth int) bool {
	model := codecPlan.Models[name]
	if depth > codecPlan.MaxDepth || model.NonNull && value == nil {
		return false
	}
	switch model.Kind {
	case "alias", "literal":
		return r.read(&model.Type, target, value, depth+1)
	case "union":
		for index := range model.Variants {
			variant := &model.Variants[index]
			switch r.context.validation.decide(variant.Root, value) {
			case quickUnknown:
				return false
			case quickNo:
				continue
			}
			wrapper := reflect.New(codecNativeTypes[variant.Name]).Elem()
			if !r.read(&variant.Type, wrapper.Field(0), value, depth+1) {
				return false
			}
			target.Set(wrapper)
			return true
		}
		return false
	case "object":
		object, ok := value.(map[string]Value)
		return ok && r.object(codecLayoutOf(name, target.Type()), target, object, depth)
	}
	return false
}

func (r codecReader) object(layout *codecLayout, target reflect.Value, object map[string]Value, depth int) bool {
	for _, name := range layout.required {
		if _, present := object[name]; !present {
			return false
		}
	}
	for name, item := range object {
		if slot, known := layout.fields[name]; known {
			if !r.read(slot.ty, target.FieldByIndex(slot.index), item, depth+1) {
				return false
			}
			continue
		}
		if layout.extras == nil {
			return false
		}
		if setter, plain := target.Addr().Interface().(interface{ SetExtra(string, Value) error }); plain && layout.extras.Kind == "primitive" {
			if setter.SetExtra(name, item) != nil {
				return false
			}
			continue
		}
		setter := target.Addr().MethodByName("SetExtra")
		extra := reflect.New(setter.Type().In(1)).Elem()
		if !r.read(layout.extras, extra, item, depth+1) || !setter.Call([]reflect.Value{reflect.ValueOf(name), extra})[0].IsNil() {
			return false
		}
	}
	return true
}

func (r codecReader) read(ty *codecType, target reflect.Value, value Value, depth int) bool {
	if depth > codecPlan.MaxDepth {
		return false
	}
	switch ty.Kind {
	case "named":
		return r.model(ty.Name, target, value, depth+1)
	case "nullable":
		// The first field says whether there is a value. The last one holds it.
		if value == nil {
			return true
		}
		target.Field(0).SetBool(true)
		return r.read(ty.Inner, target.Field(1), value, depth+1)
	case "optional":
		target.Field(0).SetBool(true)
		return value != nil && r.read(ty.Inner, target.Field(1), value, depth+1)
	case "presence":
		target.Field(0).SetBool(true)
		if value == nil {
			target.Field(1).SetBool(true)
			return true
		}
		return r.read(ty.Inner, target.Field(2), value, depth+1)
	case "pointer":
		if value == nil {
			return false
		}
		target.Set(reflect.New(target.Type().Elem()))
		return r.read(ty.Inner, target.Elem(), value, depth+1)
	case "slice":
		array, ok := value.([]Value)
		if !ok {
			return false
		}
		target.Set(reflect.MakeSlice(target.Type(), len(array), len(array)))
		for index, item := range array {
			if !r.read(ty.Inner, target.Index(index), item, depth+1) {
				return false
			}
		}
		return true
	case "map":
		object, ok := value.(map[string]Value)
		if !ok {
			return false
		}
		target.Set(reflect.MakeMapWithSize(target.Type(), len(object)))
		for name, item := range object {
			converted := reflect.New(target.Type().Elem()).Elem()
			if !r.read(ty.Inner, converted, item, depth+1) {
				return false
			}
			target.SetMapIndex(reflect.ValueOf(name), converted)
		}
		return true
	case "primitive":
		return r.primitive(ty, target, value, depth)
	}
	return false
}

func (r codecReader) primitive(ty *codecType, target reflect.Value, value Value, depth int) bool {
	switch ty.Name {
	case "Value":
		if value != nil {
			target.Set(reflect.ValueOf(value))
		}
		return true
	case "Number", "Integer":
	default:
		switch kind := target.Kind(); {
		case kind == reflect.String:
			text, ok := value.(string)
			target.SetString(text)
			return ok
		case kind == reflect.Bool:
			truth, ok := value.(bool)
			target.SetBool(truth)
			return ok
		case kind >= reflect.Int && kind <= reflect.Int64:
			if number, ok := value.(Number); ok {
				if whole, err := strconv.ParseInt(number.token, 10, target.Type().Bits()); err == nil {
					target.SetInt(whole)
					return true
				}
			}
		}
	}
	// Rare notations and kinds take the full rules, for this value only.
	converted, err := r.context.decodeType(*ty, target.Type(), value, "", depth)
	if err != nil {
		return false
	}
	target.Set(converted)
	return true
}
