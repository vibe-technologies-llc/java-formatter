package fixtures.annotations;

public class ElementOrder {

    @interface Column {
        String name();

        boolean nullable() default true;

        int length() default 255;
    }

    @interface Table {
        String name();

        Column[] columns() default {};
    }

    @interface Single {
        String value();

        int weight() default 0;
    }

    @Table(name = "t", columns = {@Column(name = "a", length = 10), @Column(name = "b", nullable = false)})
    static class Entity {

        @Column(name = "id", nullable = false, length = 20)
        long id;

        @Column(name = "label", length = 40)
        String label;

        @Column(length = 5, /* why */ name = "code")
        String code;

        @Single("plain")
        int plain;

        @Single(value = "weighted", weight = 2)
        int weighted;

        @SuppressWarnings(value = "unused")
        int unused;
    }
}
