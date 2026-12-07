package demo.add;

import java.lang.annotation.ElementType;
import java.lang.annotation.Target;

enum Plain {
    A,
    B,
    C,
}

enum Flat {
    A, B, C
}

enum Bare {
    A, B, C
}

enum WithBody {
    A(1),
    B(2);

    private final int value;

    WithBody(int value) {
        this.value = value;
    }
}

enum WithSemicolon {
    A, B;
}

enum WithSemicolonNoComma {
    A, B;
}

enum Constants {
    FIRST {
        void run() {}
    },
    SECOND {
        void run() {}
    };

    abstract void run();
}

enum Empty {
    ;
}

enum Commented {
    A, // first
    B, // second
}

enum BeforeComma {
    A,
    B/* last */ ,
}

enum CommentedBare {
    A,
    B, // last
}

enum AfterComma {
    A,
    B,
    // closing note
}

@Target({ElementType.FIELD, ElementType.METHOD})
@interface Hugged {
    String[] names() default {"a", "b"};
}

@Target({
    ElementType.FIELD, ElementType.METHOD, ElementType.TYPE,
    ElementType.PARAMETER, ElementType.CONSTRUCTOR,
})
@interface HuggedLong {}

@interface Many {
    String[] first() default {};

    int[] second() default {1, 2, 3};
}

@Many(
        first = {
            "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta",
            "theta", "iota", "kappa",
        },
        second = {1, 2})
class Annotated {
    int[] flat = {1, 2, 3};

    int[] bare = {1, 2, 3};

    int[] empty = {};

    int[] lone = {1};

    int[] fill = {
        1000000, 2000000, 3000000, 4000000, 5000000, 6000000, 7000000, 8000000,
        9000000, 10000000, 11000000,
    };

    int[] fillWithComma = {
        1000000, 2000000, 3000000, 4000000, 5000000, 6000000, 7000000, 8000000,
        9000000, 10000000, 11000000,
    };

    int[][] nested = {{1, 2}, {3, 4}, {5, 6}};

    int[][] nestedBroken = {{1, 2}, {3, 4}};

    String[] calls = {
        String.valueOf(1),
        String.valueOf(2),
        String.valueOf(3),
        String.valueOf(4),
        String.valueOf(5),
    };

    int[] commented = {
        1, // one
        2, // two
    };

    int[] commentedBare = {
        1,
        2, // two
    };

    int[] commentedSum = {
        1,
        10000 + 8 * 60,
        10000 + 7 * 60, // sum
    };

    int[] blockComma = {1, 2/* two */ ,};

    int[] closing = {
        1,
        2,
    // end
    };

    Object created = new int[] {1, 2, 3};

    Object createdBroken = new String[] {
        "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta",
        "iota",
    };
}
