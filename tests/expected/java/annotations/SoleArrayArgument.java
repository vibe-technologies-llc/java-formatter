import java.lang.annotation.ElementType;
import java.lang.annotation.Target;

@Target({
    ElementType.TYPE_USE, ElementType.TYPE_PARAMETER, ElementType.FIELD, ElementType.METHOD, ElementType.PARAMETER,
    ElementType.LOCAL_VARIABLE
})
@interface Huggable {
}

class Usage {

    @SuppressWarnings({
        "unchecked", "rawtypes", "deprecation", "removal", "serial", "unused", "cast", "fallthrough", "static"
    })
    void run() {
    }

    @SuppressWarnings(
        /* why */ {"unchecked", "rawtypes", "deprecation", "removal", "serial", "unused", "cast", "fallthrough"})
    void commented() {
    }
}
