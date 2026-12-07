package fixtures.comments;

public class FormatterOff {

    // @formatter:off
    static final int[][] MATRIX = {
        { 1, 0, 0 },
        { 0, 1, 0 },
        { 0, 0, 1 },
    };
    // @formatter:on

    void formatted() {
        int x = 1;
    }

    // java-formatter:off
    void   kept(  ) {   int   y=2 ;   }
    // java-formatter:on
}
