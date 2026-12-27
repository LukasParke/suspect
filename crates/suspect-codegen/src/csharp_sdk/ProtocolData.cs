/// <summary>Loads the protocol plan, which states every repeated part once, and restores one operation when it is first used.</summary>
internal static class ProtocolData
{
    private static readonly JsonElement Data = Load();
    private static readonly string Key = Data.GetProperty("key").GetString()!;
    private static readonly JsonElement[] Shared = Data.GetProperty("shared").EnumerateArray().ToArray();
    private static readonly Lazy<JsonElement>[] Operations = Data.GetProperty("value").GetProperty("operations").EnumerateArray().Select(operation => new Lazy<JsonElement>(() => Restore(operation))).ToArray();
    private static JsonElement Load()
    {
        using var stream = typeof(ProtocolData).Assembly.GetManifestResourceStream("Suspect.ProtocolPlan.json") ?? throw new InvalidOperationException("Protocol plan missing");
        using var document = JsonDocument.Parse(stream, new JsonDocumentOptions { MaxDepth = 256 });
        return document.RootElement.Clone();
    }
    private static JsonElement Restore(JsonElement value)
    {
        using var output = new global::System.IO.MemoryStream();
        using (var writer = new Utf8JsonWriter(output)) Restore(writer, value);
        output.Position = 0;
        using var document = JsonDocument.Parse(output, new JsonDocumentOptions { MaxDepth = 256 });
        return document.RootElement.Clone();
    }
    private static void Restore(Utf8JsonWriter writer, JsonElement value)
    {
        if (value.ValueKind == JsonValueKind.Array)
        {
            writer.WriteStartArray();
            foreach (var item in value.EnumerateArray()) Restore(writer, item);
            writer.WriteEndArray();
        }
        else if (value.ValueKind != JsonValueKind.Object) value.WriteTo(writer);
        else if (value.TryGetProperty(Key, out var place)) Restore(writer, Shared[place.GetInt32()]);
        else
        {
            writer.WriteStartObject();
            foreach (var member in value.EnumerateObject()) { writer.WritePropertyName(member.Name); Restore(writer, member.Value); }
            writer.WriteEndObject();
        }
    }
    internal static JsonElement Operation(int index) => Operations[index].Value;
    internal static byte[]? Header(JsonElement header, IReadOnlyDictionary<string, IReadOnlyList<string>> values)
    {
        if (values.TryGetValue(header.GetProperty("name").GetString()!, out var value)) return WireEncoding.HeaderJson(header, value);
        if (header.GetProperty("required").GetBoolean()) throw new CodecException(CodecErrorKind.InvalidValue, "Required header is absent", ProtocolRuntime.Source(header.GetProperty("source").GetProperty("terminal")));
        return null;
    }
}
