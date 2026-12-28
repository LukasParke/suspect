package {package};

import java.io.IOException;
import java.util.*;
import static {package}.JsonRuntime.*;

/** A plan file of this package. It is ordinary JSON with a line for each member,
 * and a line for each entry of the long lists. Only the entries that a program
 * needs are parsed, so a large contract does not slow down the first call.
 */
final class PlanRows {
    /** Lines from first (inclusive) to end (exclusive). */
    private record Lines(int first, int end) {}
    private final byte[] bytes;
    private final int[] starts;
    private final Map<String, Lines> lists = new HashMap<>();
    private final JsonObject members;

    PlanRows(String file) {
        try (var stream = PlanRows.class.getResourceAsStream(file)) {
            if (stream == null) throw new IllegalStateException("the package has no " + file);
            bytes = stream.readNBytes(MAX_PROGRAM_BYTES + 1);
        } catch (IOException error) { throw new IllegalStateException("cannot read " + file + " of the package"); }
        if (bytes.length > MAX_PROGRAM_BYTES) throw new IllegalStateException(file + " of the package is too large");
        starts = lineStarts(bytes);
        // The first line opens the document and the last one closes it.
        var single = new LinkedHashMap<String, JsonValue>();
        int last = starts.length - 2;
        for (int line = 1; line < last; line++) {
            int start = starts[line], end = end(line);
            if (bytes[end - 1] != '[') {
                String member = "{" + new String(bytes, start, end - start, java.nio.charset.StandardCharsets.UTF_8) + "}";
                single.putAll(((JsonObject) JsonRuntime.parseProgram(member.getBytes(java.nio.charset.StandardCharsets.UTF_8))).values());
                continue;
            }
            int first = line + 1;
            do line++; while (bytes[starts[line]] != ']');
            // The names of the lists are plain words: "name":[
            lists.put(new String(bytes, start + 1, end - start - 4, java.nio.charset.StandardCharsets.UTF_8), new Lines(first, line));
        }
        members = new JsonObject(single);
    }
    private static int[] lineStarts(byte[] bytes) {
        int count = 1;
        for (byte value : bytes) if (value == '\n') count++;
        int[] starts = new int[count];
        for (int at = 0, line = 0; at < bytes.length; at++) if (bytes[at] == '\n') starts[++line] = at + 1;
        return starts;
    }
    /** Where the text of a line ends, without the comma to the next one. */
    private int end(int line) {
        int end = starts[line + 1] - 1;
        return bytes[end - 1] == ',' ? end - 1 : end;
    }
    /** The members that are not lists of rows. */
    JsonObject members() { return members; }
    boolean isList(String name) { return lists.containsKey(name); }
    /** The entries of a list. Each access parses the entry again; callers keep what they use. */
    List<JsonValue> list(String name) {
        Lines lines = Objects.requireNonNull(lists.get(name), name);
        return new AbstractList<>() {
            @Override public JsonValue get(int index) {
                int line = lines.first() + Objects.checkIndex(index, size());
                return JsonRuntime.parseProgram(Arrays.copyOfRange(bytes, starts[line], end(line)));
            }
            @Override public int size() { return lines.end() - lines.first(); }
        };
    }
}
