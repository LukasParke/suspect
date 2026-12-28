package {package};

/** Typed SDK failure. The message names the operation, the place and the reason. It never holds a value that was sent or received: read {@link #capture()} for the bounded body bytes. */
public class SdkException extends RuntimeException {
    private static final long serialVersionUID = 1L;
    private final String kind, source, schemaSource, instancePath, detail;
    private final int status;
    private final byte[] capture;
    private final boolean truncated;
    public SdkException(String kind, String source, int status, byte[] capture, boolean truncated) {
        this(kind, source, status, capture, truncated, "", "");
    }
    public SdkException(String kind, String source, int status, byte[] capture, boolean truncated, String schemaSource, String instancePath) {
        this(kind, source, status, capture, truncated, schemaSource, instancePath, "");
    }
    SdkException(String kind, String source, int status, byte[] capture, boolean truncated, String schemaSource, String instancePath, String detail) {
        super(describe(kind, source, status, instancePath, detail));
        this.kind = kind; this.source = source; this.status = status; this.capture = capture.clone(); this.truncated = truncated;
        this.schemaSource = schemaSource; this.instancePath = instancePath; this.detail = detail;
    }
    protected SdkException(SdkException value) { this(value.kind, value.source, value.status, value.capture, value.truncated, value.schemaSource, value.instancePath, value.detail); }
    public String kind() { return kind; }
    public String source() { return source; }
    public int status() { return status; }
    public byte[] capture() { return capture.clone(); }
    public boolean truncated() { return truncated; }
    public String schemaSource() { return schemaSource; }
    public String instancePath() { return instancePath; }

    private static String describe(String kind, String source, int status, String instancePath, String detail) {
        String what = switch (kind) {
            case "transport" -> "the request failed";
            case "timeout" -> "the request took too long";
            case "cancelled" -> "the call was cancelled";
            case "closed" -> "the client is closed";
            case "missing-credential" -> "no credentials";
            case "invalid-request" -> "the input is not valid";
            case "invalid-response" -> "the response does not match the API description";
            case "unexpected-response" -> "the API description does not declare this response";
            case "resource-limit" -> "a size limit was reached";
            case "api" -> "the server answered with an error";
            default -> kind.replace('-', ' ');
        };
        return operation(source) + ": " + what + (status == 0 ? "" : " (HTTP " + status + ")")
            + (instancePath.isEmpty() ? "" : ": " + CodecException.safe(instancePath)) + (detail.isEmpty() ? "" : ": " + detail);
    }
    /** The operation as people know it: {@code GET /pets/{petId}} for {@code #/paths/~1pets~1{petId}/get}. */
    private static String operation(String source) {
        String[] parts = source.substring(source.indexOf('#') + 1).split("/");
        if (parts.length < 4 || !parts[1].equals("paths")) return source;
        return parts[parts.length - 1].toUpperCase(java.util.Locale.ROOT) + " " + parts[2].replace("~1", "/").replace("~0", "~");
    }
    /** The plain part of a transport failure. Other texts can hold the URL and its query. */
    static String transportReason(Throwable cause) {
        boolean plain = cause instanceof java.net.ConnectException || cause instanceof java.net.UnknownHostException || cause instanceof javax.net.ssl.SSLException;
        return cause.getClass().getSimpleName() + (plain && cause.getMessage() != null ? ": " + CodecException.safe(cause.getMessage()) : "");
    }
}
