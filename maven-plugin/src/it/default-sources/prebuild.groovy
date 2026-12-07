def write(String relative, String content) {
    def file = new File(basedir, relative)

    file.parentFile.mkdirs()
    file.setText(content, 'UTF-8')
}

def pom = new File(basedir, 'pom.xml').getText('UTF-8')

write('formatted-pom.xml', pom)
write('pom.xml', pom.replace('\n    <modelVersion>', '\n<modelVersion>'))
write('target/generated-sources/demo/demo/Generated.java', """package demo;
public class Generated{public static void main(String[] args){int x=1;System.out.println(x);}}
""")
write('target/Stray.java', """package demo;
public class Stray{public static void main(String[] args){int x=1;System.out.println(x);}}
""")
true
