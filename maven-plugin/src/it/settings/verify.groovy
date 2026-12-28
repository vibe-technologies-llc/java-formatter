def read(String relative) {
    new File(basedir, relative).getText('UTF-8')
}

assert read('src/main/java/demo/App.java') == """package demo;

public class App {

  public static void main(String[] args) {
    final int x = 1;

    System.out.println(x);
  }
}
"""
