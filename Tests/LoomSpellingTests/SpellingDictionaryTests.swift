@testable import LoomSpelling
import XCTest

final class SpellingDictionaryTests: XCTestCase {
    private func check(_ dictionary: LoomSpellingDictionary, right: String, wrong: String, file: StaticString = #filePath, line: UInt = #line) {
        for word in right.split(separator: " ") { XCTAssertTrue(dictionary.accepts(String(word)), String(word), file: file, line: line) }
        for word in wrong.split(separator: " ") { XCTAssertFalse(dictionary.accepts(String(word)), String(word), file: file, line: line) }
    }

    func testEnglishFormsFollowTheAffixRules() throws {
        check(try SpellingSamples.english(), right: "world worlds world's parties boxes boxed phoned untie untied unties doubted",
              wrong: "worldes partys boxs tieed unworld unphoned worlds's teh")
    }

    func testRussianForms() throws {
        check(try SpellingSamples.russian(), right: "машина машины машине машину машиной машин делал делала делаю гуляет привет Привет МАШИНЫ Москве",
              wrong: "машинв приветы делати москве гулят мошина")
    }

    func testLetterCase() throws {
        check(try SpellingSamples.english(), right: "Hello HELLO London LONDON LONDON'S NASA NASA's OpenOffice OPENOFFICE kPa",
              wrong: "hELLO heLLo london nasa Nasa openoffice Openoffice KPA Kpa")
    }

    func testAForbiddenWordBeatsTheFormsOfAnother() throws {
        check(try SpellingSamples.english(), right: "doubted", wrong: "undoubted Undoubted UNDOUBTED")
    }

    func testNumbersDotsAndHyphens() throws {
        let dictionary = try SpellingSamples.english()
        check(dictionary, right: "42 3.14 1,000,000 2-3 world. hello... hello-world -hello hello- phone’s", wrong: "3..14 hello-teh teh-hello hello--teh")
        check(try SpellingSamples.russian(), right: "по-русски кто-то машина-лампа", wrong: "по-машине по-рускки")
    }

    func testTurkishKeepsItsTwoLettersApart() throws {
        let dictionary = try SpellingSamples.dictionary("SET UTF-8\nLANG tr_TR\n", "2\nışık\nizin\n")
        check(dictionary, right: "Işık IŞIK İzin İZİN", wrong: "İşık Izin IZIN")
    }

    func testCompoundsUseTheirPlaces() throws {
        let dictionary = try SpellingSamples.dictionary("""
        SET UTF-8
        COMPOUNDMIN 3
        COMPOUNDBEGIN b
        COMPOUNDMIDDLE m
        COMPOUNDEND e
        ONLYINCOMPOUND o
        COMPOUNDPERMITFLAG p
        CHECKCOMPOUNDDUP
        SFX S Y 1
        SFX S 0 s/pbmo .
        SFX N Y 1
        SFX N 0 en/e .
        """, "4\nArbeit/S\ntag/bme\nzimmer/beN\nhaus/o\n")
        check(dictionary, right: "Arbeit tag Arbeitstag Arbeitszimmer tagzimmer Arbeitstagzimmer", wrong: "Arbeits Arbeittag Arbeitzimmer haus tagtag zimmerhaus tagArbeit")
    }

    func testLongHungarianCompoundsFollowTheirSyllables() throws {
        let dictionary = try SpellingSamples.dictionary("""
        SET UTF-8
        LANG hu_HU
        COMPOUNDFLAG Y
        COMPOUNDWORDMAX 2 y
        COMPOUNDROOT y
        COMPOUNDSYLLABLE 6 aáeéiíoóöőuúüű
        PFX X Y 2
        PFX X 0 be .
        PFX X 0 össze .
        SFX K Y 4
        SFX K 0 ok t
        SFX K 0 okkal t
        SFX K 0 beli t
        SFX K 0 ak i
        SFX S Y 3
        SFX S 0 os/K t
        SFX S 0 i/K t
        SFX S 0 nyi/K t
        """, "7\nvásárló/YX\nközpont/YyKS\nhivatal/Y\nalap/Y\nszik/Y\nkép/Y\nalapszik\n")
        check(dictionary, right: "bevásárlóközpont bevásárlóközpontok bevásárlóközpontokkal bevásárlóközponti bevásárlóközpontiak vásárlóközpontos", wrong: "bevásárlóvásárlóközpont bevásárlóközpontos bevásárlóközpontnyi összevásárlóközpontbeli")
        check(dictionary, right: "összevásárló bevásárlóhivatal", wrong: "összevásárlóhivatal")
        check(dictionary, right: "alapszik szikkép képalap szikképalap", wrong: "alapszikkép képalapszik")
    }

    func testTheLastPartOfACompoundTakesTwoSuffixes() throws {
        let affixes = "SET UTF-8\nCOMPOUNDMIN 3\nCOMPOUNDFLAG c\nCOMPOUNDPERMITFLAG p\nSFX A Y 1\nSFX A 0 er/Bcp .\nSFX B Y 1\nSFX B 0 s/cp .\n", words = "2\nwork/Ac\nhome/c\n"
        check(try SpellingSamples.dictionary(affixes, words), right: "homework homeworker homeworkers workerhome", wrong: "workershome")
        check(try SpellingSamples.dictionary(affixes + "COMPOUNDMORESUFFIXES\n", words), right: "homeworkers workershome", wrong: "")
    }

    func testCompoundRulesReadNumbers() throws {
        let dictionary = try SpellingSamples.dictionary("SET UTF-8\nCOMPOUNDMIN 1\nONLYINCOMPOUND c\nCOMPOUNDRULE 2\nCOMPOUNDRULE n*1t\nCOMPOUNDRULE n*mp\n",
                                                        "6\n0/nm\n1/n1\n2/nm\n1th/tc\n2nd/pc\n1st/pc\n")
        check(dictionary, right: "22nd 101st 1011th 11th", wrong: "2th 2st1 nd st")
    }

    func testCapitalSharpS() throws {
        let dictionary = try SpellingSamples.dictionary("SET UTF-8\nCHECKSHARPS\nKEEPCASE k\n", "2\nstraße\nmaß/k\n")
        check(dictionary, right: "straße Straße STRASSE Maß MASS", wrong: "strasse STRAßEN MASSE")
    }

    func testAliasesTwoLetterFlagsAndTwoSuffixes() throws {
        let dictionary = try SpellingSamples.dictionary("""
        SET UTF-8
        FLAG long
        AF 2
        AF AaBb
        AF Cc
        SFX Aa Y 1
        SFX Aa 0 er/2 .
        SFX Bb Y 1
        SFX Bb 0 ing .
        SFX Cc Y 1
        SFX Cc 0 s .
        """, "1\nwork/1\n")
        check(dictionary, right: "work worker workers working", wrong: "works workings workerer")
    }

    func testCircumfixesNeedBothEnds() throws {
        let dictionary = try SpellingSamples.dictionary("""
        SET UTF-8
        CIRCUMFIX X
        PFX A Y 1
        PFX A 0 ge/X .
        SFX B Y 2
        SFX B 0 t/X .
        SFX B 0 e .
        """, "1\nlach/AB\n")
        check(dictionary, right: "lach lache gelacht", wrong: "gelach lacht gelache")
    }

    func testIgnoredLettersStayInConditions() throws {
        let dictionary = try SpellingSamples.dictionary("SET UTF-8\nIGNORE ()]\nSFX S Y 2\nSFX S 0 en [^r]r\nSFX S 0 s [rn]\n", "2\nmeer/S\ntafel/S\nvaar\n")
        check(dictionary, right: "meers meeren va(ar)", wrong: "vaaren tafels tafelen")
    }

    func testFlagsAreBytesNotLetters() throws {
        func bytes(_ text: String) -> [UInt8] { text.utf8.map { $0 == 0x71 ? 0xE1 : $0 == 0x77 ? 0xE2 : $0 } }
        let affixes = bytes("SET UTF-8\nSFX q Y 1\nSFX q 0 s .\nSFX w Y 1\nSFX w 0 t .\n"), words = bytes("2\ncat/q\ndog/w\n")
        let dictionary = try XCTUnwrap(LoomSpellingDictionary(affixes: affixes, words: words))
        check(dictionary, right: "cats dogt", wrong: "catt dogs")
    }

    func testOldEncodings() throws {
        let affixes: [UInt8] = Array("SET KOI8-R\nSFX A Y 1\nSFX A ".utf8) + [0xC1, 0x20, 0xD9, 0x20, 0x2E, 0x0A]
        let words: [UInt8] = [0x31, 0x0A, 0xCC, 0xC1, 0xCD, 0xD0, 0xC1, 0x2F, 0x41, 0x0A]
        let dictionary = try XCTUnwrap(LoomSpellingDictionary(affixes: affixes, words: words))
        check(dictionary, right: "лампа лампы Лампа", wrong: "лампу")
        XCTAssertNil(LoomSpellingDictionary(affixes: Array("SET ISCII-DEVANAGARI\n".utf8), words: words))
        check(try XCTUnwrap(LoomSpellingDictionary(affixes: [], words: [0x31, 0x0A, 0x63, 0x61, 0x66, 0xE9, 0x0A])), right: "café Café", wrong: "cafe")
    }

    func testAByteOrderMarkCommentsAndWindowsLines() throws {
        let affixes: [UInt8] = [0xEF, 0xBB, 0xBF] + Array("SET UTF-8\r\n# a comment\r\nSFX S Y 1 # plural\r\nSFX S 0 s . # all\r\n".utf8)
        let words: [UInt8] = [0xEF, 0xBB, 0xBF] + Array("2\r\ncat/S po:noun\r\nand\\/or\r\n".utf8)
        let dictionary = try XCTUnwrap(LoomSpellingDictionary(affixes: affixes, words: words))
        check(dictionary, right: "cat cats and/or", wrong: "ands S")
    }

    func testFlagsOfPatternsCanBeAnyLetter() throws {
        let dictionary = try SpellingSamples.dictionary("SET UTF-8\nFLAG UTF-8\nCOMPOUNDMIN 1\nCOMPOUNDRULE 1\nCOMPOUNDRULE д*(ж)\n", "2\n1/д\nth/ж\n")
        check(dictionary, right: "1th 11th", wrong: "th1 1th1")
    }
}
