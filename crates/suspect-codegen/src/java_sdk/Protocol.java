package {package};

import java.util.*;
import java.util.concurrent.atomic.AtomicReferenceArray;
import java.util.stream.IntStream;
import static {package}.JsonRuntime.*;

/** Immutable compiler-produced HTTP instructions; never an OpenAPI interpreter. */
final class Protocol {
    private Protocol() {}
    private static final PlanRows PLAN = new PlanRows("protocol-program.json");
    private static final String KEY = text(PLAN.members(),"key");
    private static final Entries SHARED = new Entries("shared"), OPERATIONS = new Entries("operations");
    static { if (number(get(PLAN.members(),"version")) != 1) throw new IllegalStateException("unsupported HTTP protocol program"); }

    /** Entries that are read on first use and then stay the same objects. */
    private static final class Entries {
        private final List<JsonValue> rows;
        private final AtomicReferenceArray<JsonValue> read;
        Entries(String name) { rows = PLAN.list(name); read = new AtomicReferenceArray<>(rows.size()); }
        JsonValue get(int index) {
            JsonValue value = read.get(index);
            if (value != null) return value;
            read.compareAndSet(index,null,restore(rows.get(index)));
            return read.get(index);
        }
        JsonArray all() { return new JsonArray(IntStream.range(0,rows.size()).mapToObj(this::get).toList()); }
    }
    /** Put back the parts that the program states once. An entry only refers to earlier entries. */
    private static JsonValue restore(JsonValue value) {
        if (value instanceof JsonArray array) return new JsonArray(array.values().stream().map(Protocol::restore).toList());
        if (!(value instanceof JsonObject object)) return value;
        JsonValue place = object.values().get(KEY);
        if (place != null) return SHARED.get((int)number(place));
        Map<String,JsonValue> members = new LinkedHashMap<>();
        object.values().forEach((name,member) -> members.put(name,restore(member)));
        return new JsonObject(members);
    }
    static JsonArray operations() { return OPERATIONS.all(); }
    static JsonObject operation(int index) { return object(OPERATIONS.get(index)); }
    /** A part of an operation: {@code /operations/<index>/...}. */
    static JsonValue at(String pointer) {
        String[] tokens = pointer.split("/",-1);
        if (tokens.length < 3 || !tokens[1].equals("operations")) throw new IllegalArgumentException("not a part of an operation");
        JsonValue value = operation(Integer.parseInt(tokens[2]));
        for (int i = 3; i < tokens.length; i++) {
            String token = tokens[i].replace("~1","/").replace("~0","~");
            value = value instanceof JsonArray array ? array.values().get(Integer.parseInt(token)) : get(object(value),token);
        }
        return value;
    }
    static JsonObject object(String pointer) { return object(at(pointer)); }
    static JsonObject object(JsonValue value) { return (JsonObject)value; }
    static JsonValue get(JsonValue value,String key) { return value instanceof JsonObject o ? o.values().getOrDefault(key,JsonNull.INSTANCE) : JsonNull.INSTANCE; }
    static List<JsonValue> array(JsonValue value) { return value instanceof JsonArray array ? array.values() : List.of(); }
    static String text(JsonValue value) { return ((JsonString)value).value(); }
    static String text(JsonValue value,String key) { return text(get(value,key)); }
    static String optionalText(JsonValue value,String key) { JsonValue v=get(value,key); return v==JsonNull.INSTANCE ? null : text(v); }
    static boolean flag(JsonValue value,String key) { return get(value,key) instanceof JsonBoolean b && b.value(); }
    static long number(JsonValue value) { return ((JsonNumber)value).exactIntegerValue(19).longValueExact(); }
    static long located(JsonValue value,String key,long fallback) { JsonValue at=get(value,key); return at==JsonNull.INSTANCE?fallback:number(get(at,"value")); }
    static String source(JsonValue value) {
        JsonValue at=get(value,"source");
        if (get(at,"use_site")!=JsonNull.INSTANCE) at=get(get(at,"use_site"),"source");
        else if (get(at,"source")!=JsonNull.INSTANCE) at=get(at,"source");
        return get(at,"document") instanceof JsonString document ? document.value()+"#"+text(at,"pointer") : "";
    }
    static String document(JsonValue origin) {
        JsonValue serving=get(get(origin,"document_base"),"source");
        if(get(serving,"document") instanceof JsonString value)return value.value();
        JsonValue at=get(get(get(origin,"source"),"terminal"),"source");
        if (at==JsonNull.INSTANCE) at=get(get(origin,"default_from"),"source");
        return at==JsonNull.INSTANCE?"":text(at,"document");
    }
}
