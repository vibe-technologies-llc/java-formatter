package fixtures.paragraphs;

import java.util.ArrayList;
import java.util.List;

public class Paragraphs {

    void example() {
        int a = 5;
        int b = 5;

        int x = a + b;

        System.out.println(x);
    }

    void subject() {
        List<String> names = new ArrayList<>();

        int size = names.size();

        names.add("a");
        names.add("b");

        assert size == 0;
        assert names.size() == 2;

        System.out.println(names);

        class Local {
        }

        System.out.println(new Local());
    }

    void alreadyApart() {
        int a = 1;

        int b = 2;
        // a comment keeps these apart as written
        int c = a + b;

        System.out.println(c);
    }
}
