package fixtures.annotations;

import java.lang.annotation.ElementType;
import java.lang.annotation.Repeatable;
import java.lang.annotation.Target;

@Deprecated
@SuppressWarnings("serial")
public class SortedAlphabetically implements java.io.Serializable {

    @Target({ElementType.TYPE_USE, ElementType.FIELD, ElementType.METHOD})
    @interface Nullable {
    }

    @interface Ok {
    }

    @Repeatable(Tags.class)
    @interface Tag {
        String value();
    }

    @interface Tags {
        Tag[] value();
    }

    @Nullable
    @Override
    @SuppressWarnings("unchecked")
    public String toString() {
        return "x";
    }

    @Nullable @Ok String field;

    @Ok @Tag("longer") @Tag("a") String tagged;

    @SuppressWarnings("unused")
    // keeps the two apart
    @Ok
    void commented(@Nullable @Ok String value) {
        @Ok @SuppressWarnings("unused") int local = 1;
    }

    @Deprecated
    @Ok
    /* stays */ @Nullable
    void inlineComment() {
    }

    public @Nullable String typeAnnotation() {
        return null;
    }
}
