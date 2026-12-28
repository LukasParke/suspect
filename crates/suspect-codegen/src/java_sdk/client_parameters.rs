//! The `ClientParameters` class: header parameters that a client sends itself.
use super::{
    SdkPlan,
    models::{javadoc, q},
};
use crate::http_protocol::{ClientParameterPlan, client_parameters};

const HOOKS: &[(&str, &str)] = &[
    (
        "        final RequestOptions choices;\n",
        "        final ClientParameters parameters;\n",
    ),
    (
        "            credentials=Map.copyOf(b.credentials);",
        "parameters=b.parameters;",
    ),
    (
        "            private final RequestOptions.Builder choices=RequestOptions.builder();\n",
        "            private ClientParameters parameters=ClientParameters.builder().build();\n",
    ),
    (
        "            public Builder maxRetries(int value){choices.maxRetries(value);return this;}\n",
        "            /** Sent with every operation that declares them. @param value parameters @return builder */\n            public Builder parameters(ClientParameters value){parameters=Objects.requireNonNull(value);return this;}\n",
    ),
    (
        "throw new IllegalArgumentException(\"missing required parameter\");\n",
        r#"        for(JsonValue used:array(get(wire,"client_parameters"))){
            String member=text(used,"member"),name=text(used,"name"),value=options.parameters.value(member);
            if(value==null){if(flag(used,"required"))throw new SdkException("invalid-request",op.source(),0,new byte[0],false,"","",member+" is required: set it with HttpRuntime.Options.Builder.parameters");continue;}
            if(value.chars().anyMatch(c1->c1!='\t'&&Character.isISOControl(c1)))throw new SdkException("invalid-request",op.source(),0,new byte[0],false,"","","control character in the client parameter "+member);
            headers.put(name,value);
        }
"#,
    ),
];

pub(super) fn runtime(plan: &SdkPlan, runtime: &str) -> String {
    client_parameters::hooked(plan.protocol(), runtime, HOOKS)
}

/// `ClientParameters.java` without its package line.
pub(super) fn source(plan: &SdkPlan) -> Option<String> {
    let parameters = plan.protocol().client_parameters();
    if parameters.is_empty() {
        return None;
    }
    let mut code = String::from(
        r#"import java.util.*;

/** Values that belong to the client and not to one call. The client sends each one with every operation that declares it. */
public final class ClientParameters {
    private final Map<String,String> values;
    private ClientParameters(Map<String,String> values){this.values=Map.copyOf(values);}
    String value(String member){return values.get(member);}
    /** Begin without any value. @return builder */
    public static Builder builder(){return new Builder();}
    /** Mutable construction of immutable parameters. */
    public static final class Builder {
        private final Map<String,String> values=new HashMap<>();
        private Builder(){}
        private Builder set(String member,String value){if(value==null)values.remove(member);else values.put(member,value);return this;}
"#,
    );
    for parameter in parameters {
        let member = parameter.member();
        let deprecated = if parameter.deprecated() {
            ("\n         * @deprecated The API description says so.", "        @Deprecated\n")
        } else {
            ("", "")
        };
        code.push_str(&format!(
            "        /**\n         * {}\n         * @param value the value, or null to leave it out\n         * @return builder{}\n         */\n{}        public Builder {member}(String value){{return set({},value);}}\n",
            javadoc(&parameter.summary()),
            deprecated.0,
            deprecated.1,
            q(member),
        ));
    }
    code.push_str("        /** Take a snapshot. @return parameters */\n        public ClientParameters build(){return new ClientParameters(values);}\n    }\n}\n");
    Some(code)
}

/// `ClientParameters.builder().clientIdentifier("abc123").build()`
pub(super) fn literal(parameters: &[&ClientParameterPlan]) -> String {
    let set: String = parameters
        .iter()
        .map(|parameter| format!(".{}({})", parameter.member(), q(parameter.sample())))
        .collect();
    format!("ClientParameters.builder(){set}.build()")
}
