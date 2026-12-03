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

    @Table(columns = {@Column(length = 10, name = "a"), @Column(nullable = false, name = "b")}, name = "t")
    static class Entity {
        @Column(length = 20, nullable = false, name = "id")
        long id;

        @Column(name = "label", length = 40)
        String label;

        @Column(length = 5, /* why */ name = "code")
        String code;

        @Single("plain")
        int plain;

        @Single(weight = 2, value = "weighted")
        int weighted;

        @SuppressWarnings(value = "unused")
        int unused;
    }
}
